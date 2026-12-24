//! Comandos da tela do Assistente. A chave entra por aqui e nunca volta.

use std::io;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewWindow};
use zeroize::Zeroizing;

use super::{
    engine,
    model::{Body, Category, Conversation, Problem, ProviderId},
    now_ms, policy,
    provider::{self, Model},
    respond, slot,
    store::{NewConversation, Store},
    time::Clock,
    tools::{self, Desk, Policy, Sample},
    Assistant, LiveView,
};
use crate::core::actions::{effects::Desktop, ActionCore, Cancel};

const TEXT_LIMIT: usize = 16_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderView {
    id: ProviderId,
    external: bool,
    model: Option<String>,
    key_saved: bool,
    consent: Option<Vec<Category>>,
    consent_at_utc_ms: Option<i64>,
    retention: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    provider: Option<ProviderId>,
    token_limit: i64,
    providers: Vec<ProviderView>,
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
        Problem::KeyMissing => "Salve uma chave de API deste provedor primeiro.",
        Problem::KeyRefused => {
            "O provedor recusou a chave. Confira se ela foi copiada inteira e se ainda está ativa."
        }
        Problem::Network => "O provedor não respondeu. Confira a internet e tente de novo.",
        Problem::Quota => "A conta deste provedor está sem crédito.",
        Problem::RateLimited => "O provedor pediu para esperar. Tente de novo em instantes.",
        Problem::Overloaded => "O provedor está sobrecarregado. Tente de novo em instantes.",
        Problem::LocalUnavailable => {
            "O Ollama não respondeu neste computador. Abra o Ollama e tente de novo."
        }
        _ => "O provedor não respondeu como esperado. Tente de novo.",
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
    let (provider, token_limit) = store.preference().map_err(storage)?;
    let providers = ProviderId::ALL
        .into_iter()
        .map(|id| {
            let saved = store.provider(id).map_err(storage)?;
            Ok(ProviderView {
                id,
                external: id.external(),
                model: saved
                    .model
                    .or_else(|| provider::default_model(id).map(str::to_owned)),
                key_saved: saved.key_saved,
                consent: saved.consent,
                consent_at_utc_ms: saved.consent_at_utc_ms,
                retention: tools::retention(id),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Status {
        provider,
        token_limit,
        providers,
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

fn create(store: &Store, text: &str) -> Result<String, String> {
    let id = store
        .preference()
        .map_err(storage)?
        .0
        .ok_or("Escolha um provedor para o Assistente primeiro.")?;
    let model = store
        .provider(id)
        .map_err(storage)?
        .model
        .or_else(|| provider::default_model(id).map(str::to_owned))
        .ok_or("Escolha um modelo para este provedor.")?;
    // Só o Ollama informa se o modelo usa ferramentas. Sem suporte, a conversa segue sem elas.
    let supported = id.external()
        || provider::open(id, None)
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

/// Envia uma pergunta. Sem `conversation`, começa uma com o provedor escolhido.
#[tauri::command]
pub(crate) async fn assistant_send(
    window: WebviewWindow,
    conversation: Option<String>,
    text: String,
    offset_minutes: i32,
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
            None => create(&store, &text)?,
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

fn client(state: &Assistant, provider: ProviderId) -> Result<Box<dyn provider::Provider>, String> {
    let key = state.key(provider).map_err(|_| {
        "O cofre de senhas do sistema não respondeu. Desbloqueie a sessão e tente de novo."
    })?;
    provider::open(provider, key).map_err(|problem| explain(problem).into())
}

#[tauri::command]
pub(crate) async fn assistant_models(
    window: WebviewWindow,
    provider: ProviderId,
) -> Result<Vec<Model>, String> {
    run(window, move |_, state| {
        client(state, provider)?
            .models(&Cancel::default())
            .map_err(|problem| explain(problem).into())
    })
    .await
}

/// Escolhe o provedor e o modelo das próximas conversas. As antigas ficam como estão.
#[tauri::command]
pub(crate) async fn assistant_choose(
    window: WebviewWindow,
    provider: Option<ProviderId>,
    model: Option<String>,
    token_limit: i64,
) -> Result<Status, String> {
    run(window, move |_, state| {
        if !(10_000..=5_000_000).contains(&token_limit) {
            return Err(
                "O limite por conversa deve ficar entre 10 mil e 5 milhões de tokens.".into(),
            );
        }
        let store = state.store().map_err(storage)?;
        if let (Some(provider), Some(model)) = (provider, model) {
            if model.is_empty()
                || model.len() > 200
                || !model.bytes().all(|byte| byte.is_ascii_graphic())
            {
                return Err("Este nome de modelo não é válido.".into());
            }
            store.set_model(provider, &model).map_err(storage)?;
        }
        store
            .set_preference(provider, token_limit)
            .map_err(storage)?;
        status(state)
    })
    .await
}

/// Confere a chave com o provedor e a guarda no cofre do sistema.
#[tauri::command]
pub(crate) async fn assistant_save_key(
    window: WebviewWindow,
    provider: ProviderId,
    key: String,
) -> Result<Status, String> {
    let key = Zeroizing::new(key);
    run(window, move |_, state| {
        let key = Zeroizing::new(key.trim().to_owned());
        if !provider.external()
            || !(16..=512).contains(&key.len())
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err("Esta chave não parece completa. Copie-a de novo na página do provedor.".into());
        }
        let checked = provider::open(provider, Some(key.clone()))
            .and_then(|client| client.models(&Cancel::default()));
        if checked == Err(Problem::KeyRefused) {
            return Err(explain(Problem::KeyRefused).into());
        }
        let store = state.store().map_err(storage)?;
        state
            .directory()
            .and_then(|directory| slot(directory, provider).replace(key.as_bytes()))
            .map_err(|_| "O cofre de senhas do sistema não guardou a chave. Desbloqueie a sessão e tente de novo.")?;
        store.set_key_saved(provider, true).map_err(storage)?;
        status(state)
    })
    .await
}

#[tauri::command]
pub(crate) async fn assistant_remove_key(
    window: WebviewWindow,
    provider: ProviderId,
) -> Result<Status, String> {
    run(window, move |_, state| {
        if provider.external() {
            state
                .directory()
                .and_then(|directory| slot(directory, provider).remove())
                .map_err(|_| "O cofre de senhas do sistema não removeu a chave. Desbloqueie a sessão e tente de novo.")?;
        }
        state
            .store()
            .and_then(|store| store.set_key_saved(provider, false))
            .map_err(storage)?;
        status(state)
    })
    .await
}

/// Autoriza as categorias escolhidas, ou retira tudo quando `categories` falta.
#[tauri::command]
pub(crate) async fn assistant_consent(
    window: WebviewWindow,
    provider: ProviderId,
    categories: Option<Vec<Category>>,
) -> Result<Status, String> {
    run(window, move |_, state| {
        if !provider.external() {
            return Err("O provedor local não precisa de autorização.".into());
        }
        let categories = categories.map(|mut list| {
            list.sort_unstable();
            list.dedup();
            list
        });
        state
            .store()
            .and_then(|store| store.set_consent(provider, categories.as_deref(), now_ms()))
            .map_err(storage)?;
        status(state)
    })
    .await
}

/// O texto exato que uma consulta desta categoria enviaria agora. Nada sai do computador.
#[tauri::command]
pub(crate) async fn assistant_preview(
    window: WebviewWindow,
    provider: ProviderId,
    category: Category,
    categories: Vec<Category>,
    offset_minutes: i32,
) -> Result<String, String> {
    run(window, move |app, _| {
        let policy = Policy {
            external: provider.external(),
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
