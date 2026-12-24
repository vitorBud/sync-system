//! ChatGPT com o plano da pessoa, pela API de Respostas. Limites do acesso:
//! https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations
//! As respostas não ficam armazenadas lá: o histórico vai daqui, com os itens de raciocínio
//! devolvidos como vieram.

use std::sync::Arc;

use serde_json::{json, Value};
use zeroize::Zeroizing;

use super::{
    http, read_json, unless_cancelled, Account, Body, Call, Cancel, Lines, Model, Problem,
    Provider, Reply, Request, Stop, Usage,
};

const ADDRESS: &str = "https://api.openai.com";

/// De onde vem o token. `true` pede um novo, quando o atual foi recusado.
type Access = Box<dyn Fn(bool, &Cancel) -> Result<Zeroizing<String>, Problem> + Send + Sync>;

pub(super) struct Chatgpt {
    client: reqwest::Client,
    address: String,
    access: Access,
}

impl Chatgpt {
    pub(super) fn new(account: Arc<Account>) -> Result<Self, Problem> {
        Ok(Self {
            client: http(false)?,
            address: ADDRESS.into(),
            access: Box::new(move |renew, cancel| account.access(renew, cancel)),
        })
    }

    fn send(
        &self,
        request: reqwest::RequestBuilder,
        cancel: &Cancel,
    ) -> Result<reqwest::Response, Problem> {
        let mut renew = false;
        loop {
            // Fora do bloco assíncrono: a renovação também espera a rede.
            let token = (self.access)(renew, cancel)?;
            let request = request.try_clone().ok_or(Problem::Failed)?;
            let sent = tauri::async_runtime::block_on(async {
                unless_cancelled(request.bearer_auth(token.as_str()).send(), cancel).await
            });
            let response = sent?.map_err(|_| Problem::Network)?;
            let status = response.status().as_u16();
            if status == 200 {
                return Ok(response);
            }
            if status == 401 && !renew {
                renew = true;
                continue;
            }
            let body = tauri::async_runtime::block_on(read_json(response, cancel));
            return Err(problem(status, &body.unwrap_or(Value::Null)["error"]));
        }
    }
}

/// Antes de a resposta começar, a recusa pode vir sem código, só com o estado HTTP.
fn problem(status: u16, error: &Value) -> Problem {
    match (status, error["code"].as_str()) {
        (_, Some("subscription_sharing_usage_limit_exceeded" | "insufficient_quota")) => {
            Problem::PlanLimit
        }
        (
            _,
            Some(
                "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable",
            ),
        ) => Problem::Overloaded,
        (_, Some("subscription_sharing_invalid_user")) | (401, _) => Problem::SignedOut,
        (_, Some("context_length_exceeded")) | (413, _) => Problem::TooLong,
        (_, Some("model_not_found")) => Problem::ModelMissing,
        (_, Some("subscription_sharing_unsupported_capability")) if error["param"] == "model" => {
            Problem::ModelMissing
        }
        (_, Some("subscription_sharing_route_not_supported")) => Problem::Failed,
        (403, _) => Problem::NotEligible,
        (_, Some("rate_limit_exceeded")) | (429, _) => Problem::RateLimited,
        (_, Some("server_error" | "server_is_overloaded")) | (500.., _) => Problem::Overloaded,
        _ => Problem::Failed,
    }
}

fn body(request: &Request<'_>) -> Value {
    let mut input = Vec::new();
    for message in request.messages {
        match message {
            Body::User { text, context, .. } => {
                input.push(json!({ "role": "user", "content": format!("{context}\n\n{text}") }));
            }
            Body::Assistant {
                native: Some(Value::Array(items)),
                ..
            } => input.extend(items.iter().cloned()),
            Body::Assistant { text, .. } if !text.is_empty() => {
                input.push(json!({ "role": "assistant", "content": text }));
            }
            Body::Assistant { .. } => {}
            Body::Tools { results } => input.extend(results.iter().map(|result| {
                json!({ "type": "function_call_output", "call_id": result.call_id, "output": result.content })
            })),
        }
    }
    let tools: Vec<_> = request
        .tools
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| {
            json!({
                "type": "function", "name": tool["name"], "description": tool["description"],
                "parameters": tool["schema"], "strict": false,
            })
        })
        .collect();
    // Este acesso só aceita funções agrupadas.
    let tools = if tools.is_empty() {
        json!([])
    } else {
        json!([{
            "type": "namespace", "name": "sync",
            "description": "Consultas e pedidos do SYNC, o aplicativo em que esta conversa acontece.",
            "tools": tools,
        }])
    };
    json!({
        "model": request.model,
        "instructions": request.system,
        "input": input,
        "tools": tools,
        "include": ["reasoning.encrypted_content"],
        "store": false,
        "stream": true,
    })
}

fn finish(text: String, items: Vec<Value>, response: &Value) -> Result<Reply, Problem> {
    let mut calls = Vec::new();
    let mut refused = false;
    for item in &items {
        match item["type"].as_str() {
            Some("function_call") => {
                let field = |key: &str| item[key].as_str().map(str::to_owned);
                calls.push(Call {
                    id: field("call_id").ok_or(Problem::Failed)?,
                    name: field("name").ok_or(Problem::Failed)?,
                    // Um JSON quebrado vira um erro da ferramenta, que o modelo pode corrigir.
                    input: serde_json::from_str(item["arguments"].as_str().unwrap_or_default())
                        .unwrap_or_else(|_| json!("inválido")),
                });
            }
            Some("message") => {
                refused |= item["content"]
                    .as_array()
                    .is_some_and(|parts| parts.iter().any(|part| part["type"] == "refusal"));
            }
            _ => {}
        }
    }
    let stop = match (
        response["status"].as_str(),
        response["incomplete_details"]["reason"].as_str(),
    ) {
        (Some("incomplete"), Some("content_filter")) => Stop::Refused,
        (Some("incomplete"), _) => Stop::Length,
        _ if refused => Stop::Refused,
        _ if calls.is_empty() => Stop::Done,
        _ => Stop::Tools,
    };
    let count = |key: &str| response["usage"][key].as_i64().unwrap_or(0);
    Ok(Reply {
        text,
        calls,
        stop,
        usage: Usage {
            input: count("input_tokens"),
            output: count("output_tokens"),
        },
        native: Some(Value::Array(items)),
    })
}

impl Provider for Chatgpt {
    fn respond(
        &self,
        request: &Request<'_>,
        on_text: &mut dyn FnMut(&str),
        cancel: &Cancel,
    ) -> Result<Reply, Problem> {
        let call = self
            .client
            .post(format!("{}/v1/responses", self.address))
            .json(&body(request));
        let response = self.send(call, cancel)?;
        tauri::async_runtime::block_on(async {
            let mut lines = Lines::new(response);
            let (mut text, mut items) = (String::new(), Vec::new());
            while let Some(line) = lines.next(cancel).await? {
                let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                    continue;
                };
                if data == "[DONE]" {
                    break;
                }
                let mut event: Value = serde_json::from_str(data).map_err(|_| Problem::Failed)?;
                match event["type"].as_str() {
                    Some("response.output_text.delta") => {
                        let new = event["delta"].as_str().unwrap_or_default();
                        text.push_str(new);
                        on_text(new);
                    }
                    Some("response.output_item.done") => items.push(event["item"].take()),
                    Some("response.completed" | "response.incomplete") => {
                        return finish(text, items, &event["response"]);
                    }
                    Some("response.failed") => {
                        return Err(problem(0, &event["response"]["error"]));
                    }
                    Some("error") => return Err(problem(0, &event)),
                    _ => {}
                }
            }
            Err(Problem::Network)
        })
    }

    /// Os modelos que a conta oferece, na ordem que a OpenAI sugere.
    fn models(&self, cancel: &Cancel) -> Result<Vec<Model>, Problem> {
        let response = self.send(
            self.client.get(format!("{}/v1/models", self.address)),
            cancel,
        )?;
        let list = tauri::async_runtime::block_on(read_json(response, cancel))?;
        Ok(list["models"]
            .as_array()
            .ok_or(Problem::Failed)?
            .iter()
            .filter(|model| model["visibility"] == "list")
            .filter_map(|model| {
                let id = model["slug"].as_str()?;
                Some(Model {
                    id: id.into(),
                    name: model["display_name"].as_str().unwrap_or(id).into(),
                    tools: None,
                    bytes: None,
                    heavy: false,
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{exchange, serve, Exchange};
    use super::*;

    fn client(address: String) -> Chatgpt {
        Chatgpt {
            client: http(true).unwrap(),
            address,
            access: Box::new(|renew, _| {
                Ok(Zeroizing::new(if renew { "novo" } else { "atual" }.into()))
            }),
        }
    }

    fn respond(client: &Chatgpt, messages: &[Body]) -> Result<Reply, Problem> {
        let request = Request {
            model: "m",
            system: "s",
            tools: &json!([{ "name": "list_devices", "description": "d", "schema": {} }]),
            messages,
        };
        client.respond(&request, &mut |_| {}, &Cancel::default())
    }

    #[test]
    fn reasoning_goes_back_unchanged_and_nothing_is_stored_there() {
        let reasoning =
            json!({ "type": "reasoning", "id": "r1", "encrypted_content": "abc", "summary": [] });
        let stream = format!(
            "event: response.output_text.delta\ndata: {{\"type\":\"response.output_text.delta\",\"delta\":\"Oi\"}}\n\ndata: {}\n\ndata: {}\n\ndata: {}\n\n",
            json!({ "type": "response.output_item.done", "item": reasoning }),
            json!({ "type": "response.output_item.done", "item": {
                "type": "function_call", "call_id": "c9", "name": "list_devices", "arguments": "{}" } }),
            json!({ "type": "response.completed", "response": {
                "status": "completed", "usage": { "input_tokens": 9, "output_tokens": 2 } } }),
        );
        let (address, seen) = serve(vec![
            Exchange::new(200, &stream),
            Exchange::new(200, &stream),
        ]);
        let client = client(address);
        let reply = respond(&client, &exchange(None)).unwrap();
        assert_eq!((reply.text.as_str(), reply.stop), ("Oi", Stop::Tools));
        assert_eq!(reply.calls[0].id, "c9");
        assert_eq!((reply.usage.input, reply.usage.output), (9, 2));
        let first = seen.recv().unwrap();
        assert!(first.head.contains("authorization: Bearer atual"));
        let sent: Value = serde_json::from_str(&first.body).unwrap();
        assert_eq!(
            (&sent["store"], &sent["stream"]),
            (&json!(false), &json!(true))
        );
        assert!(sent.get("max_output_tokens").is_none());
        assert_eq!(sent["tools"][0]["type"], "namespace");
        assert_eq!(sent["tools"][0]["tools"][0]["name"], "list_devices");

        respond(&client, &exchange(reply.native)).unwrap();
        let sent: Value = serde_json::from_str(&seen.recv().unwrap().body).unwrap();
        assert_eq!(sent["input"][1], reasoning);
        assert_eq!(sent["input"][2]["call_id"], "c9");
        assert_eq!(sent["input"][3]["type"], "function_call_output");
    }

    #[test]
    fn failures_say_whether_it_is_the_account_the_plan_or_the_service() {
        let error = |code: &str| json!({ "error": { "code": code } }).to_string();
        let failed = |code: &str| {
            let event =
                json!({ "type": "response.failed", "response": { "error": { "code": code } } });
            format!("data: {event}\n\n")
        };
        let limit = "subscription_sharing_usage_limit_exceeded";
        for (status, body, expected) in [
            (429, error(limit), Problem::PlanLimit),
            // O limite também pode chegar depois de a resposta começar.
            (200, failed(limit), Problem::PlanLimit),
            (
                403,
                error("subscription_sharing_user_not_eligible"),
                Problem::NotEligible,
            ),
            (
                403,
                json!({ "detail": "região" }).to_string(),
                Problem::NotEligible,
            ),
            (
                503,
                error("subscription_sharing_usage_unavailable"),
                Problem::Overloaded,
            ),
            (503, "fora do ar".into(), Problem::Overloaded),
            (429, error("rate_limit_exceeded"), Problem::RateLimited),
            (400, error("context_length_exceeded"), Problem::TooLong),
            (
                400,
                json!({ "error": { "code": "subscription_sharing_unsupported_capability",
                "param": "model" } })
                .to_string(),
                Problem::ModelMissing,
            ),
        ] {
            let (address, _seen) = serve(vec![Exchange::new(status, &body)]);
            let result = respond(&client(address), &exchange(None));
            assert_eq!(result.err(), Some(expected), "{status} {body}");
        }
    }

    #[test]
    fn a_refused_token_is_renewed_once_and_only_listed_models_appear() {
        let models = json!({ "models": [
            { "slug": "b", "display_name": "Modelo B", "visibility": "list" },
            { "slug": "x", "display_name": "Interno", "visibility": "hide" },
            { "slug": "a", "visibility": "list" },
        ] });
        let (address, seen) = serve(vec![
            Exchange::new(401, r#"{"detail":"x"}"#),
            Exchange::new(200, &models.to_string()),
            Exchange::new(401, "{}"),
            Exchange::new(401, "{}"),
        ]);
        let client = client(address);
        let found = client.models(&Cancel::default()).unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|model| (&*model.id, &*model.name))
            .collect();
        assert_eq!(found, [("b", "Modelo B"), ("a", "a")]);
        assert!(seen.recv().unwrap().head.contains("Bearer atual"));
        assert!(seen.recv().unwrap().head.contains("Bearer novo"));
        assert_eq!(
            client.models(&Cancel::default()).err(),
            Some(Problem::SignedOut)
        );
    }
}
