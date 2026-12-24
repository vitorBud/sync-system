//! API da Anthropic, pelo SDK oficial e com a chave da pessoa.

use std::time::Duration;

use anthropic::{
    types::{beta::messages::MessageCreateParams, models::ModelListParams},
    ApiErrorKind, CallError, Client, ClientBuilder, StreamError,
};
use serde_json::{json, Value};

use super::{
    unless_cancelled, Body, Call, Cancel, Model, Problem, Provider, Reply, Request, Stop, Usage,
    MAX_OUTPUT,
};

const FALLBACK: &str = "server-side-fallback-2026-07-01";

/// O SDK descreve o computador em cada pedido. A resposta não depende disso, então não sai.
const MACHINE: [&str; 4] = [
    "x-stainless-os",
    "x-stainless-arch",
    "x-stainless-runtime",
    "x-stainless-runtime-version",
];

pub(super) struct Anthropic(Client);

impl Anthropic {
    pub(super) fn new(key: &str) -> Result<Self, Problem> {
        // O SDK usa o provedor de criptografia do processo, o mesmo do atualizador.
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        Self::with(ClientBuilder::new().api_key(key))
    }

    /// `ClientBuilder::new` não lê variáveis de ambiente: nem a chave nem o endereço mudam por
    /// fora.
    fn with(builder: ClientBuilder) -> Result<Self, Problem> {
        MACHINE
            .iter()
            .fold(builder, |builder, name| {
                builder.remove_default_header(*name)
            })
            .max_retries(2)
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map(Self)
            .map_err(|_| Problem::KeyRefused)
    }
}

/// Modelos em que uma recusa pode ser refeita por outro modelo, no próprio servidor.
fn has_fallback(model: &str) -> bool {
    [
        "claude-opus-5",
        "claude-fable-5",
        "claude-sonnet-5-5",
        "claude-sonnet-5-6",
    ]
    .iter()
    .any(|family| model.starts_with(family))
}

fn body(request: &Request<'_>) -> Value {
    let mut messages: Vec<Value> = Vec::new();
    let mut push = |role: &str, content: Vec<Value>| match messages.last_mut() {
        Some(last) if last["role"] == role => {
            if let Some(blocks) = last["content"].as_array_mut() {
                blocks.extend(content);
            }
        }
        _ => messages.push(json!({ "role": role, "content": content })),
    };
    for message in request.messages {
        match message {
            Body::User { text, context, .. } => push(
                "user",
                vec![
                    json!({ "type": "text", "text": context }),
                    json!({ "type": "text", "text": text }),
                ],
            ),
            Body::Assistant {
                native: Some(Value::Array(blocks)),
                ..
            } => push("assistant", blocks.clone()),
            Body::Assistant { text, .. } if !text.trim().is_empty() => {
                push("assistant", vec![json!({ "type": "text", "text": text })]);
            }
            Body::Assistant { .. } => {}
            Body::Tools { results } => push(
                "user",
                results
                    .iter()
                    .map(|result| {
                        json!({
                            "type": "tool_result", "tool_use_id": result.call_id,
                            "content": result.content, "is_error": result.error,
                        })
                    })
                    .collect(),
            ),
        }
    }
    let tools: Vec<_> = request
        .tools
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| {
            json!({
                "name": tool["name"], "description": tool["description"],
                "input_schema": tool["schema"],
            })
        })
        .collect();
    let mut body = json!({
        "model": request.model,
        "max_tokens": MAX_OUTPUT,
        "system": request.system,
        "messages": messages,
        "cache_control": { "type": "ephemeral" },
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools);
    }
    if has_fallback(request.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

fn api(kind: ApiErrorKind, message: Option<&str>) -> Problem {
    // A API responde 400 também quando falta crédito ou a conversa não cabe no modelo.
    let says = |text: &str| message.is_some_and(|message| message.contains(text));
    match kind {
        ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => Problem::KeyRefused,
        ApiErrorKind::PaymentRequired => Problem::Quota,
        ApiErrorKind::NotFound => Problem::ModelMissing,
        ApiErrorKind::ContentTooLarge => Problem::TooLong,
        ApiErrorKind::RateLimit => Problem::RateLimited,
        ApiErrorKind::Overloaded
        | ApiErrorKind::InternalServerError
        | ApiErrorKind::ServiceUnavailable
        | ApiErrorKind::GatewayTimeout => Problem::Overloaded,
        ApiErrorKind::BadRequest if says("credit balance") => Problem::Quota,
        ApiErrorKind::BadRequest if says("too long") => Problem::TooLong,
        _ => Problem::Failed,
    }
}

fn call(error: &CallError) -> Problem {
    match error {
        CallError::Api(error) => api(error.kind(), error.message()),
        CallError::Timeout(_) | CallError::Connection(_) => Problem::Network,
        _ => Problem::Failed,
    }
}

fn stream(error: &StreamError) -> Problem {
    match error {
        StreamError::Event(event) => api(event.kind(), event.message()),
        StreamError::Timeout(_) | StreamError::Connection(_) => Problem::Network,
        _ => Problem::Failed,
    }
}

/// O que volta na próxima pergunta: tudo como veio. Quando outro modelo assumiu no meio, o
/// raciocínio e as chamadas do primeiro saem, e a marca da troca fica no lugar.
fn echo(blocks: &[Value]) -> Vec<Value> {
    let boundary = blocks.iter().rposition(|block| block["type"] == "fallback");
    blocks
        .iter()
        .enumerate()
        .filter(|(index, block)| {
            boundary.is_none_or(|boundary| *index >= boundary)
                || matches!(block["type"].as_str(), Some("text" | "fallback"))
        })
        .map(|(_, block)| block.clone())
        .collect()
}

fn reply(message: &Value) -> Result<Reply, Problem> {
    let blocks = echo(message["content"].as_array().ok_or(Problem::Failed)?);
    let (mut text, mut calls) = (String::new(), Vec::new());
    for block in &blocks {
        match block["type"].as_str() {
            Some("text") => text.push_str(block["text"].as_str().unwrap_or_default()),
            Some("tool_use") => calls.push(Call {
                id: block["id"].as_str().ok_or(Problem::Failed)?.to_owned(),
                name: block["name"].as_str().ok_or(Problem::Failed)?.to_owned(),
                input: block["input"].clone(),
            }),
            _ => {}
        }
    }
    let count = |key: &str| message["usage"][key].as_i64().unwrap_or(0);
    Ok(Reply {
        text,
        calls,
        stop: match message["stop_reason"].as_str() {
            Some("tool_use") => Stop::Tools,
            Some("end_turn" | "stop_sequence") => Stop::Done,
            Some("max_tokens" | "model_context_window_exceeded") => Stop::Length,
            Some("refusal") => Stop::Refused,
            _ => return Err(Problem::Failed),
        },
        usage: Usage {
            input: count("input_tokens")
                + count("cache_creation_input_tokens")
                + count("cache_read_input_tokens"),
            output: count("output_tokens"),
        },
        native: Some(Value::Array(blocks)),
    })
}

impl Provider for Anthropic {
    fn respond(
        &self,
        request: &Request<'_>,
        on_text: &mut dyn FnMut(&str),
        cancel: &Cancel,
    ) -> Result<Reply, Problem> {
        let mut params: MessageCreateParams =
            serde_json::from_value(body(request)).map_err(|_| Problem::Failed)?;
        if has_fallback(request.model) {
            params = params.add_beta(FALLBACK);
        }
        tauri::async_runtime::block_on(async {
            let opening = self.0.beta().messages().create_stream(params).accumulate();
            let mut events = unless_cancelled(async { opening.await }, cancel)
                .await?
                .map_err(|error| call(&error))?;
            while let Some(event) = unless_cancelled(events.try_next(), cancel)
                .await?
                .map_err(|error| stream(&error))?
            {
                if let Some(text) = event.text_delta() {
                    on_text(text);
                }
            }
            let message = events
                .final_message()
                .await
                .map_err(|error| stream(&error))?;
            reply(&serde_json::to_value(&message).map_err(|_| Problem::Failed)?)
        })
    }

    fn models(&self, cancel: &Cancel) -> Result<Vec<Model>, Problem> {
        tauri::async_runtime::block_on(async {
            let mut pages = self.0.models().list(ModelListParams::new()).auto_pager();
            let mut models = Vec::new();
            while let Some(model) = unless_cancelled(pages.try_next(), cancel)
                .await?
                .map_err(|error| call(&error))?
            {
                models.push(Model {
                    id: model.id.clone(),
                    name: model.display_name.clone(),
                    tools: None,
                });
                if models.len() >= 100 {
                    break;
                }
            }
            Ok(models)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::exchange;
    use super::*;
    use anthropic::transport::mock::MockHttpClient;

    fn client(mock: &MockHttpClient) -> Anthropic {
        Anthropic::with(
            ClientBuilder::new()
                .api_key("chave-de-teste")
                .http_client(mock.clone())
                .initial_retry_delay(Duration::ZERO)
                .max_retry_delay(Duration::ZERO),
        )
        .unwrap()
    }

    fn respond(client: &Anthropic, messages: &[Body]) -> Result<(Reply, String), Problem> {
        let request = Request {
            model: "claude-opus-5-6",
            system: "s",
            tools: &json!([{ "name": "list_devices", "description": "d",
                "schema": { "type": "object", "properties": {} } }]),
            messages,
        };
        let mut streamed = String::new();
        client
            .respond(
                &request,
                &mut |text| streamed.push_str(text),
                &Cancel::default(),
            )
            .map(|reply| (reply, streamed))
    }

    fn turn(mock: &MockHttpClient) {
        let start = |index: u32, block: Value| {
            (
                "content_block_start",
                json!({ "type": "content_block_start", "index": index, "content_block": block }),
            )
        };
        let delta = |index: u32, delta: Value| {
            (
                "content_block_delta",
                json!({ "type": "content_block_delta", "index": index, "delta": delta }),
            )
        };
        let stop = |index: u32| {
            (
                "content_block_stop",
                json!({ "type": "content_block_stop", "index": index }),
            )
        };
        mock.push_events([
            ("message_start", json!({ "type": "message_start", "message": {
                "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
                "content": [], "stop_reason": null, "stop_sequence": null,
                "usage": { "input_tokens": 10, "cache_read_input_tokens": 5, "output_tokens": 1 } } })),
            start(0, json!({ "type": "thinking", "thinking": "", "signature": "" })),
            delta(0, json!({ "type": "signature_delta", "signature": "assinatura" })),
            stop(0),
            start(1, json!({ "type": "text", "text": "" })),
            delta(1, json!({ "type": "text_delta", "text": "Vou ver." })),
            stop(1),
            start(2, json!({ "type": "tool_use", "id": "tu_1", "name": "list_devices", "input": {} })),
            stop(2),
            ("message_delta", json!({ "type": "message_delta",
                "delta": { "stop_reason": "tool_use", "stop_sequence": null },
                "usage": { "output_tokens": 7 } })),
            ("message_stop", json!({ "type": "message_stop" })),
        ]);
    }

    #[test]
    fn thinking_goes_back_unchanged_and_the_history_only_grows() {
        let mock = MockHttpClient::new();
        turn(&mock);
        turn(&mock);
        let client = client(&mock);
        let (reply, streamed) = respond(&client, &exchange(None)).unwrap();
        assert_eq!((streamed.as_str(), reply.stop), ("Vou ver.", Stop::Tools));
        assert_eq!(reply.calls[0].id, "tu_1");
        assert_eq!((reply.usage.input, reply.usage.output), (15, 7));
        let first = mock.last_request();
        assert_eq!(first.header("authorization"), Some("Bearer chave-de-teste"));
        for name in MACHINE {
            assert_eq!(first.header(name), None);
        }
        assert!(first.header("anthropic-beta").unwrap().contains(FALLBACK));
        assert_eq!(first.json()["fallbacks"], "default");

        respond(&client, &exchange(reply.native)).unwrap();
        let sent = mock.last_request().json();
        assert_eq!(sent["messages"][0], first.json()["messages"][0]);
        assert_eq!(sent["messages"][1]["content"][0]["type"], "thinking");
        assert_eq!(sent["messages"][1]["content"][0]["signature"], "assinatura");
        // O resultado e a pergunta seguinte formam uma só mensagem da pessoa.
        assert_eq!(sent["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(sent["messages"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn failures_say_whether_it_is_the_key_the_credit_or_the_size() {
        let mock = MockHttpClient::new();
        let error = |kind: &str, message: &str| {
            json!({ "type": "error", "error": { "type": kind, "message": message } }).to_string()
        };
        mock.push_json(401, error("authentication_error", "invalid x-api-key"));
        mock.push_json(
            400,
            error("invalid_request_error", "Your credit balance is too low"),
        );
        mock.push_json(
            400,
            error("invalid_request_error", "prompt is too long: 1 > 0"),
        );
        mock.push_json(404, error("not_found_error", "model: x"));
        let client = client(&mock);
        for expected in [
            Problem::KeyRefused,
            Problem::Quota,
            Problem::TooLong,
            Problem::ModelMissing,
        ] {
            assert_eq!(respond(&client, &exchange(None)).err(), Some(expected));
        }
    }

    #[test]
    fn after_a_model_change_only_what_the_api_accepts_goes_back() {
        let kinds = |blocks: &[Value]| -> Vec<String> {
            echo(blocks)
                .iter()
                .map(|block| block["type"].as_str().unwrap().to_owned())
                .collect()
        };
        let block = |kind: &str| json!({ "type": kind });
        let plain = [block("thinking"), block("text"), block("tool_use")];
        assert_eq!(kinds(&plain), ["thinking", "text", "tool_use"]);
        let changed = [
            block("thinking"),
            block("text"),
            block("tool_use"),
            block("fallback"),
            block("thinking"),
            block("text"),
        ];
        assert_eq!(kinds(&changed), ["text", "fallback", "thinking", "text"]);
    }
}
