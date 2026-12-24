//! Comandos da tela do Assistente. Nenhum token passa por aqui.

use std::io;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

use super::{
    engine,
    model::{Body, Category, Conversation, Problem, ProviderId},
    now_ms, policy,
    provider::Model,
    respond,
    store::{NewConversation, Store},
    time::Clock,
    tools::{self, Desk, Policy, Sample},
    Assistant, LiveView,
};
use crate::core::actions::{effects::Desktop, ActionCore, Cancel};

const TEXT_LIMIT: usize = 16_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatgptView {
    signed_in: bool,
    /// Já houve uma entrada, e a próxima usa o mesmo registro.
    known: bool,
    email: Option<String>,
    model: Option<String>,
    consent: Option<Vec<Category>>,
    consent_at_utc_ms: Option<i64>,
    retention: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    token_limit: i64,
    chatgpt: ChatgptView,
    /// Modelo do Ollama escolhido para emergências.
    emergency: Option<String>,
    signing_in: bool,
    live: Option<LiveView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MessageView {
    id: i64,
    at_utc_ms: i64,
    body: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Opened {
    conversation: Conversation,
    messages: Vec<MessageView>,
    live: Option<LiveView>,
}

const STORAGE: &str =
    "O histórico do Assistente não pôde ser aberto. Confira o espaço em disco e tente de novo.";

fn storage(error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "Esta conversa não existe mais.",
        io::ErrorKind::InvalidInput => "Escreva um nome para a conversa.",
        _ => STORAGE,
    }
    .into()
}

fn explain(problem: Problem) -> &'static str {
    match problem {
        Problem::SignedOut => "A conexão com o ChatGPT terminou. Entre de novo.",
        Problem::VaultLocked => {
            "O cofre de senhas do sistema não respondeu. Desbloqueie a sessão e tente de novo."
        }
        Problem::NotEligible => {
            "O ChatGPT não permite usar o plano nesta conta, região ou espaço de trabalho."
        }
        Problem::Network => "A OpenAI não respondeu. Confira a internet e tente de novo.",
        Problem::PlanLimit => {
            "O limite de uso do seu plano, ou o do SYNC dentro dele, foi atingido."
        }
        Problem::RateLimited => "O ChatGPT pediu para esperar. Tente de novo em instantes.",
        Problem::Overloaded => "O ChatGPT está indisponível agora. Tente de novo em instantes.",
        Problem::LocalUnavailable => {
            "O Ollama não respondeu neste computador. Abra o Ollama e tente de novo."
        }
        _ => "O serviço não respondeu como esperado. Tente de novo.",
    }
}

async fn run<T: Send + 'static>(
    window: WebviewWindow,
    operation: impl FnOnce(&AppHandle, &Assistant) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Janela não autorizada.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let app = window.app_handle();
        operation(app, &app.state::<Assistant>())
    })
    .await
    .map_err(|_| "Não foi possível concluir agora.")?
}

fn status(state: &Assistant) -> Result<Status, String> {
    let store = state.store().map_err(storage)?;
    let account = store.registration().map_err(storage)?;
    let chatgpt = store.provider(ProviderId::Chatgpt).map_err(storage)?;
    Ok(Status {
        token_limit: store.token_limit().map_err(storage)?,
        chatgpt: ChatgptView {
            signed_in: account.signed_in,
            known: account.client_id.is_some(),
            email: account.email,
            model: chatgpt.model,
            consent: chatgpt.consent,
            consent_at_utc_ms: chatgpt.consent_at_utc_ms,
            retention: tools::RETENTION,
        },
        emergency: store.provider(ProviderId::Ollama).map_err(storage)?.model,
        signing_in: state.signing().is_some(),
        live: state.view(),
    })
}

#[tauri::command]
pub(crate) async fn assistant_status(window: WebviewWindow) -> Result<Status, String> {
    run(window, |_, state| status(state)).await
}

#[tauri::command]
pub(crate) async fn assistant_conversations(
    window: WebviewWindow,
    term: String,
) -> Result<Vec<Conversation>, String> {
    run(window, move |_, state| {
        let term: String = term.chars().take(120).collect();
        state
            .store()
            .and_then(|store| store.conversations(&term))
            .map_err(storage)
    })
    .await
}

/// A tela não precisa do conteúdo original do provedor nem das chaves dos computadores.
fn visible(body: &Body) -> Value {
    let mut value = serde_json::to_value(body).unwrap_or_default();
    if let Some(map) = value.as_object_mut() {
        map.remove("native");
    }
    for result in value["results"].as_array_mut().into_iter().flatten() {
        if let Some(map) = result.as_object_mut() {
            map.remove("owners");
        }
    }
    value
}

#[tauri::command]
pub(crate) async fn assistant_read(window: WebviewWindow, id: String) -> Result<Opened, String> {
    run(window, move |_, state| {
        let store = state.store().map_err(storage)?;
        Ok(Opened {
            conversation: store.conversation(&id).map_err(storage)?,
            messages: store
                .messages(&id)
                .map_err(storage)?
                .into_iter()
                .map(|message| MessageView {
                    id: message.id,
                    at_utc_ms: message.at_utc_ms,
                    body: visible(&message.body),
                })
                .collect(),
            live: state.view().filter(|live| live.conversation == id),
        })
    })
    .await
}

fn create(state: &Assistant, store: &Store, text: &str, emergency: bool) -> Result<String, String> {
    let id = if emergency {
        ProviderId::Ollama
    } else {
        ProviderId::Chatgpt
    };
    if !emergency && !store.registration().map_err(storage)?.signed_in {
        return Err("Entre com o ChatGPT primeiro.".into());
    }
    let model = store
        .provider(id)
        .map_err(storage)?
        .model
        .ok_or(if emergency {
            "Escolha um modelo do Ollama para a IA de emergência."
        } else {
            "Escolha um modelo do ChatGPT."
        })?;
    // Só o Ollama informa se o modelo usa ferramentas. Sem suporte, a conversa segue sem elas.
    let supported = !emergency
        || state
            .client(id)
            .and_then(|client| client.models(&Cancel::default()))
            .map_err(explain)?
            .into_iter()
            .find(|item| item.id == model)
            .ok_or("O modelo escolhido não está mais instalado no Ollama. Escolha outro.")?
            .tools
            != Some(false);
    let (system, tools) = if supported {
        (tools::SYSTEM, tools::definitions())
    } else {
        (tools::SYSTEM_WITHOUT_TOOLS, Value::Array(Vec::new()))
    };
    store
        .create(
            &NewConversation {
                title: text,
                provider: id,
                model: &model,
                system,
                tools: &tools,
            },
            now_ms(),
        )
        .map_err(storage)
}

const BUSY: &str = "Espere a resposta atual terminar, ou pare-a, antes de perguntar de novo.";

/// Envia uma pergunta. Sem `conversation`, começa uma com o ChatGPT, ou com o modelo daqui quando
/// a pessoa pede a emergência.
#[tauri::command]
pub(crate) async fn assistant_send(
    window: WebviewWindow,
    conversation: Option<String>,
    text: String,
    offset_minutes: i32,
    emergency: bool,
) -> Result<String, String> {
    run(window, move |app, state| {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err("Escreva uma pergunta.".into());
        }
        if text.chars().count() > TEXT_LIMIT {
            return Err("A pergunta passou de 16.000 caracteres. Divida em partes.".into());
        }
        let offset_minutes = offset_minutes.clamp(-840, 840);
        if state.view().is_some() {
            return Err(BUSY.into());
        }
        let store = state.store().map_err(storage)?;
        let created = conversation.is_none();
        let id = match conversation {
            Some(id) => store.conversation(&id).map_err(storage)?.id,
            None => create(state, &store, &text, emergency)?,
        };
        let cancel = state.begin(&id).ok_or(BUSY).inspect_err(|_| {
            if created {
                let _ = store.delete(&id);
            }
        })?;
        let now = now_ms();
        let clock = Clock {
            now,
            offset: offset_minutes,
        };
        let question = Body::User {
            text,
            context: clock.describe(),
            offset_minutes,
        };
        let written =
            engine::repair(&store, &id, now).and_then(|()| store.append(&id, &question, now));
        if let Err(error) = written {
            *state.live() = None;
            return Err(storage(error));
        }
        respond(app.clone(), id.clone(), cancel);
        Ok(id)
    })
    .await
}

/// Responde de novo à última pergunta.
#[tauri::command]
pub(crate) async fn assistant_retry(window: WebviewWindow, id: String) -> Result<(), String> {
    run(window, move |app, state| {
        let store = state.store().map_err(storage)?;
        let cancel = state.begin(&id).ok_or(BUSY)?;
        if let Err(error) = store.rewind(&id) {
            *state.live() = None;
            return Err(storage(error));
        }
        respond(app.clone(), id, cancel);
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn assistant_cancel(window: WebviewWindow) -> Result<(), String> {
    run(window, |_, state| {
        state.cancel();
        Ok(())
    })
    .await
}

/// O botão do cartão. O modelo não tem como chamar isto.
#[tauri::command]
pub(crate) async fn assistant_decide(
    window: WebviewWindow,
    proposal: String,
    approved: bool,
) -> Result<(), String> {
    run(window, move |app, state| {
        if state.decide(&proposal, approved, &app.state::<ActionCore>()) {
            Ok(())
        } else {
            Err("Este pedido não vale mais. Nada foi feito.".into())
        }
    })
    .await
}

#[tauri::command]
pub(crate) async fn assistant_rename(
    window: WebviewWindow,
    id: String,
    name: String,
) -> Result<(), String> {
    run(window, move |_, state| {
        state
            .store()
            .and_then(|store| store.rename(&id, &name))
            .map_err(storage)
    })
    .await
}

/// Apaga uma conversa, ou todas quando `id` falta.
#[tauri::command]
pub(crate) async fn assistant_delete(
    window: WebviewWindow,
    id: Option<String>,
) -> Result<(), String> {
    run(window, move |_, state| {
        let busy = state
            .view()
            .is_some_and(|live| id.as_ref().is_none_or(|id| *id == live.conversation));
        if busy {
            state.cancel();
        }
        let store = state.store().map_err(storage)?;
        match &id {
            Some(id) => store.delete(id),
            None => store.clear(),
        }
        .map_err(storage)
    })
    .await
}

/// Libera mais uma cota de tokens para esta conversa.
#[tauri::command]
pub(crate) async fn assistant_raise_limit(window: WebviewWindow, id: String) -> Result<(), String> {
    run(window, move |_, state| {
        state
            .store()
            .and_then(|store| store.raise_limit(&id))
            .map_err(storage)
    })
    .await
}

fn models(state: &Assistant, provider: ProviderId) -> Result<Vec<Model>, Problem> {
    state.client(provider)?.models(&Cancel::default())
}

#[tauri::command]
pub(crate) async fn assistant_models(
    window: WebviewWindow,
    provider: ProviderId,
) -> Result<Vec<Model>, String> {
    run(window, move |_, state| {
        models(state, provider).map_err(|problem| explain(problem).into())
    })
    .await
}

/// Escolhe o modelo das próximas conversas. As antigas ficam como estão.
#[tauri::command]
pub(crate) async fn assistant_set_model(
    window: WebviewWindow,
    provider: ProviderId,
    model: String,
) -> Result<Status, String> {
    run(window, move |_, state| {
        if model.is_empty()
            || model.len() > 200
            || !model.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err("Este nome de modelo não é válido.".into());
        }
        state
            .store()
            .and_then(|store| store.set_model(provider, &model))
            .map_err(storage)?;
        status(state)
    })
    .await
}

#[tauri::command]
pub(crate) async fn assistant_set_limit(
    window: WebviewWindow,
    token_limit: i64,
) -> Result<Status, String> {
    run(window, move |_, state| {
        if !(10_000..=5_000_000).contains(&token_limit) {
            return Err(
                "O limite por conversa deve ficar entre 10 mil e 5 milhões de tokens.".into(),
            );
        }
        state
            .store()
            .and_then(|store| store.set_token_limit(token_limit))
            .map_err(storage)?;
        status(state)
    })
    .await
}

/// Abre o navegador para a pessoa entrar no ChatGPT e espera a volta. `other` troca de conta.
#[tauri::command]
pub(crate) async fn assistant_sign_in(
    window: WebviewWindow,
    other: bool,
) -> Result<Status, String> {
    run(window, move |app, state| {
        let (store, account) = state.open().map_err(storage)?;
        let cancel = Cancel::default();
        {
            let mut signing = state.signing();
            if signing.is_some() {
                return Err("Já há uma entrada em andamento no navegador.".into());
            }
            *signing = Some(cancel.clone());
        }
        // Libera a vaga mesmo se algo falhar no caminho.
        struct Finish<'a>(&'a Assistant);
        impl Drop for Finish<'_> {
            fn drop(&mut self) {
                *self.0.signing() = None;
            }
        }
        let finish = Finish(state);
        let open = |url: &str| app.opener().open_url(url, None::<&str>).is_ok();
        account
            .sign_in(other, &open, &cancel)
            .map_err(|refusal| refusal.explain())?;
        // Sem a lista agora, a tela pede a escolha depois.
        if let Ok(offered) = models(state, ProviderId::Chatgpt) {
            let chosen = store.provider(ProviderId::Chatgpt).map_err(storage)?.model;
            if !offered
                .iter()
                .any(|model| Some(&model.id) == chosen.as_ref())
            {
                if let Some(first) = offered.first() {
                    store
                        .set_model(ProviderId::Chatgpt, &first.id)
                        .map_err(storage)?;
                }
            }
        }
        drop(finish);
        status(state)
    })
    .await
}

#[tauri::command]
pub(crate) async fn assistant_cancel_sign_in(window: WebviewWindow) -> Result<(), String> {
    run(window, |_, state| {
        state.cancel_sign_in();
        Ok(())
    })
    .await
}

/// Devolve se a OpenAI confirmou o encerramento. Daqui, a conexão sai de qualquer forma.
#[tauri::command]
pub(crate) async fn assistant_sign_out(window: WebviewWindow) -> Result<bool, String> {
    run(window, |_, state| {
        let (_, account) = state.open().map_err(storage)?;
        account.sign_out().map_err(|_| {
            "O cofre de senhas do sistema não removeu a conexão. Desbloqueie a sessão e tente de novo."
                .into()
        })
    })
    .await
}

/// A página em que a pessoa vê o uso do plano e limita ou desliga o SYNC.
#[tauri::command]
pub(crate) async fn assistant_open_usage(window: WebviewWindow) -> Result<(), String> {
    run(window, |app, _| {
        app.opener()
            .open_url("https://chatgpt.com/settings/usage", None::<&str>)
            .map_err(|_| "O navegador não abriu. O uso fica em chatgpt.com, em Ajustes.".into())
    })
    .await
}

/// Autoriza as categorias escolhidas, ou retira tudo quando `categories` falta.
#[tauri::command]
pub(crate) async fn assistant_consent(
    window: WebviewWindow,
    categories: Option<Vec<Category>>,
) -> Result<Status, String> {
    run(window, move |_, state| {
        let categories = categories.map(|mut list| {
            list.sort_unstable();
            list.dedup();
            list
        });
        state
            .store()
            .and_then(|store| {
                store.set_consent(ProviderId::Chatgpt, categories.as_deref(), now_ms())
            })
            .map_err(storage)?;
        status(state)
    })
    .await
}

/// O texto exato que uma consulta desta categoria enviaria agora. Nada sai do computador.
#[tauri::command]
pub(crate) async fn assistant_preview(
    window: WebviewWindow,
    category: Category,
    categories: Vec<Category>,
    offset_minutes: i32,
) -> Result<String, String> {
    run(window, move |app, _| {
        let policy = Policy {
            external: true,
            categories: categories.into_iter().chain([category]).collect(),
            owners: super::owners(app),
        };
        let desk = Desk {
            core: &app.state::<ActionCore>(),
            effects: &Desktop(app.clone()),
            names: &Sample::default(),
            policy,
            clock: Clock {
                now: now_ms(),
                offset: offset_minutes.clamp(-840, 840),
            },
            cancel: &Cancel::default(),
            preview: true,
        };
        tools::preview(&desk, category).map_err(|failure| tools::explain(&failure))
    })
    .await
}

/// Por que uma conversa antiga não pode continuar, se for o caso.
#[tauri::command]
pub(crate) async fn assistant_blocked(
    window: WebviewWindow,
    id: String,
) -> Result<Option<Problem>, String> {
    run(window, move |app, state| {
        let store = state.store().map_err(storage)?;
        let provider = store.conversation(&id).map_err(storage)?.provider;
        let messages = store.messages(&id).map_err(storage)?;
        Ok(match policy(app, &store, provider) {
            None => Some(Problem::NoConsent),
            Some(policy) => engine::revoked(messages.iter().map(|message| &message.body), &policy)
                .then_some(Problem::ConsentChanged),
        })
    })
    .await
}
