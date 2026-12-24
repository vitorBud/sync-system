//! Conduz uma resposta: modelo, ferramentas, confirmações e de volta ao modelo. O histórico só
//! cresce, e o que foi dito fica gravado mesmo quando a resposta para no meio.

use std::{collections::HashSet, io};

use super::{
    model::{
        Body, Call, Card, Category, Conversation, Decided, Decision, Problem, ToolResult, Usage,
    },
    provider::{Provider, Request, Stop},
    store::Store,
    time::Clock,
    tools::{self, Desk, Plan, Policy, Stored},
};
use crate::core::actions::{
    runner::{Effects, Reason},
    Action, ActionCore, Authority, Cancel,
};

/// Consultas seguidas numa mesma resposta. Um modelo preso num ciclo para aqui.
const MAX_STEPS: usize = 8;
/// Chamadas aceitas de uma vez.
const MAX_CALLS: usize = 8;

pub(super) enum Answer {
    /// A aprovação de uso único, criada pelo gesto na tela.
    Approved(String),
    Declined,
    Expired,
    Cancelled,
}

/// A pessoa do outro lado: vê o andamento e decide sobre cada ação.
pub(super) trait Person {
    fn text(&self, new: &str);
    /// Começou uma consulta, ou voltou a escrever.
    fn using(&self, tool: Option<&str>);
    /// Uma mensagem foi gravada.
    fn saved(&self);
    fn ask(&self, action: &Action, card: &Card) -> Answer;
}

pub(super) struct Engine<'a> {
    pub(super) store: &'a Store,
    pub(super) provider: &'a dyn Provider,
    pub(super) core: &'a ActionCore,
    pub(super) effects: &'a dyn Effects,
    /// Lida de novo a cada passo, para que retirar a autorização valha na hora.
    pub(super) policy: &'a dyn Fn() -> Option<Policy>,
    pub(super) person: &'a dyn Person,
    pub(super) cancel: &'a Cancel,
    pub(super) now: &'a dyn Fn() -> i64,
}

fn stopped(text: String, problem: Problem, usage: Usage) -> Body {
    Body::Assistant {
        text,
        calls: Vec::new(),
        native: None,
        problem: Some(problem),
        usage,
    }
}

/// Resposta que nem chegou a começar.
pub(super) fn problem(problem: Problem) -> Body {
    stopped(String::new(), problem, Usage::default())
}

fn unanswered(call: &Call) -> ToolResult {
    ToolResult {
        call_id: call.id.clone(),
        tool: call.name.clone(),
        content: r#"{"error":"A resposta foi interrompida antes desta consulta."}"#.into(),
        error: true,
        categories: Vec::new(),
        owners: Vec::new(),
        sources: Vec::new(),
        decided: None,
    }
}

/// O histórico tem dados que não podem mais sair.
pub(super) fn revoked<'a>(messages: impl IntoIterator<Item = &'a Body>, policy: &Policy) -> bool {
    messages.into_iter().any(|body| {
        matches!(body, Body::Tools { results } if results.iter().any(|result| {
            result.categories.iter().any(|category| !policy.allows(*category))
                || result.owners.iter().any(|owner| !policy.allows_owner(owner))
        }))
    })
}

impl Engine<'_> {
    fn append(&self, id: &str, body: &Body) -> io::Result<()> {
        self.store.append(id, body, (self.now)())?;
        self.person.saved();
        Ok(())
    }

    fn history(&self, id: &str) -> io::Result<Vec<Body>> {
        let messages = self.store.messages(id)?;
        Ok(messages.into_iter().map(|message| message.body).collect())
    }

    /// Responde à última pergunta gravada.
    pub(super) fn answer(&self, id: &str) -> io::Result<()> {
        for step in 0..=MAX_STEPS {
            let conversation = self.store.conversation(id)?;
            let messages = self.history(id)?;
            let external = conversation.provider.external();
            let problem = match (self.policy)() {
                _ if self.cancel.is_cancelled() => Some(Problem::Cancelled),
                None => Some(Problem::NoConsent),
                Some(policy) if revoked(&messages, &policy) => Some(Problem::ConsentChanged),
                _ if step == MAX_STEPS => Some(Problem::TooManySteps),
                _ if external
                    && conversation.usage.input + conversation.usage.output
                        >= conversation.token_limit =>
                {
                    Some(Problem::TokenLimit)
                }
                _ => None,
            };
            if let Some(problem) = problem {
                return self.append(id, &self::problem(problem));
            }
            let calls = match self.turn(&conversation, &messages)? {
                Some(calls) => calls,
                None => return Ok(()),
            };
            let offset = messages.iter().rev().find_map(|body| match body {
                Body::User { offset_minutes, .. } => Some(*offset_minutes),
                _ => None,
            });
            let results = calls
                .iter()
                .enumerate()
                .map(|(index, call)| {
                    if index >= MAX_CALLS || self.cancel.is_cancelled() {
                        return unanswered(call);
                    }
                    self.person.using(Some(&call.name));
                    self.run(id, call, offset.unwrap_or(0))
                })
                .collect();
            self.append(id, &Body::Tools { results })?;
            self.person.using(None);
        }
        Ok(())
    }

    /// Uma ida ao modelo. Devolve as ferramentas pedidas, ou nada quando a resposta acabou.
    fn turn(
        &self,
        conversation: &Conversation,
        messages: &[Body],
    ) -> io::Result<Option<Vec<Call>>> {
        let request = Request {
            model: &conversation.model,
            system: &conversation.system,
            tools: &conversation.tools,
            messages,
        };
        let mut partial = String::new();
        let reply = self.provider.respond(
            &request,
            &mut |new| {
                partial.push_str(new);
                self.person.text(new);
            },
            self.cancel,
        );
        let reply = match reply {
            Ok(reply) => reply,
            Err(problem) => {
                self.append(
                    &conversation.id,
                    &stopped(partial, problem, Usage::default()),
                )?;
                return Ok(None);
            }
        };
        let body = match reply.stop {
            // Uma chamada cortada no meio não vale, então o conteúdo original também sai.
            Stop::Length => stopped(reply.text, Problem::LengthLimit, reply.usage),
            Stop::Refused => stopped(String::new(), Problem::Refused, reply.usage),
            Stop::Done | Stop::Tools => Body::Assistant {
                text: reply.text,
                calls: reply.calls.clone(),
                native: reply.native,
                problem: None,
                usage: reply.usage,
            },
        };
        self.append(&conversation.id, &body)?;
        Ok((reply.stop == Stop::Tools && !reply.calls.is_empty()).then_some(reply.calls))
    }

    fn run(&self, id: &str, call: &Call, offset: i32) -> ToolResult {
        let mut result = unanswered(call);
        let names = Stored {
            store: self.store,
            conversation: id,
        };
        let Some(policy) = (self.policy)() else {
            return result;
        };
        let desk = Desk {
            core: self.core,
            effects: self.effects,
            names: &names,
            policy,
            clock: Clock {
                now: (self.now)(),
                offset,
            },
            cancel: self.cancel,
            preview: false,
        };
        match desk.plan(&call.name, &call.input) {
            Err(failure) if failure.reason == Reason::Cancelled => {}
            Err(failure) => result.content = tools::failure_text(&failure),
            Ok(Plan::Answer(answer)) => {
                result.error = false;
                result.content = answer.content;
                result.categories = answer.categories.into_iter().collect();
                result.owners = answer.owners.into_iter().collect();
                result.sources = answer.sources;
            }
            Ok(Plan::Confirm { action, card }) => self.confirm(&action, card, &mut result),
        }
        result
    }

    fn confirm(&self, action: &Action, card: Card, result: &mut ToolResult) {
        let say = |status: &str, message: &str| {
            serde_json::json!({ "status": status, "message": message }).to_string()
        };
        let (decision, message) = match self.person.ask(action, &card) {
            Answer::Declined => {
                result.content = say("declined", "A pessoa recusou. Nada foi feito.");
                (Decision::Declined, None)
            }
            Answer::Expired => {
                result.content = say("expired", "A pessoa não respondeu a tempo. Nada foi feito.");
                (Decision::Expired, None)
            }
            Answer::Cancelled => {
                result.content = say("cancelled", "A pessoa cancelou. Nada foi feito.");
                (Decision::Cancelled, None)
            }
            Answer::Approved(approval) => {
                let authority = Authority::Assistant {
                    approval: Some(&approval),
                };
                match self.core.run(self.effects, action, authority, self.cancel) {
                    Ok(outcome) => {
                        let (done, message) = tools::report(action, &outcome);
                        result.error = !done;
                        result.content = say(if done { "requested" } else { "failed" }, &message);
                        (Decision::Approved, Some(message))
                    }
                    Err(failure) => {
                        let message = tools::explain(&failure);
                        result.content = say("failed", &message);
                        (Decision::Approved, Some(message))
                    }
                }
            }
        };
        if decision != Decision::Approved {
            result.error = false;
        }
        result.decided = Some(Decided {
            card,
            decision,
            failed: result.error,
            message,
        });
    }
}

/// Autorização em vigor. Vazia quando o provedor externo não tem consentimento.
pub(super) fn policy(
    external: bool,
    consent: Option<Vec<Category>>,
    owners: impl FnOnce() -> HashSet<String>,
) -> Option<Policy> {
    if !external {
        return Some(Policy::default());
    }
    consent.map(|categories| Policy {
        external: true,
        categories: categories.into_iter().collect(),
        owners: owners(),
    })
}

/// Completa chamadas sem resultado, de quando o SYNC fechou no meio. Sem isso, o provedor recusa
/// a conversa inteira.
pub(super) fn repair(store: &Store, id: &str, now: i64) -> io::Result<()> {
    let messages = store.messages(id)?;
    let Some(Body::Assistant { calls, .. }) = messages.last().map(|message| &message.body) else {
        return Ok(());
    };
    if calls.is_empty() {
        return Ok(());
    }
    let results = calls.iter().map(unanswered).collect();
    store.append(id, &Body::Tools { results }, now)
}
