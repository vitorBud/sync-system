//! API de Respostas da OpenAI, com a chave da pessoa. As respostas não ficam armazenadas lá para
//! consulta: o histórico vai daqui, com os itens de raciocínio devolvidos como vieram.

use serde_json::{json, Value};
use zeroize::Zeroizing;

use super::{
    http, read_json, unless_cancelled, Body, Call, Cancel, Lines, Model, Problem, Provider, Reply,
    Request, Stop, Usage, MAX_OUTPUT,
};

const ADDRESS: &str = "https://api.openai.com";
/// Famílias que não conversam por texto.
const OTHER_USES: [&str; 9] = [
    "audio",
    "realtime",
    "image",
    "transcribe",
    "tts",
    "search",
    "instruct",
    "embedding",
    "moderation",
];

pub(super) struct Openai {
    client: reqwest::Client,
    address: String,
    key: Zeroizing<String>,
}

impl Openai {
    pub(super) fn new(key: Zeroizing<String>) -> Result<Self, Problem> {
        Ok(Self {
            client: http(false)?,
            address: ADDRESS.into(),
            key,
        })
    }

    async fn send(
        &self,
        request: reqwest::RequestBuilder,
        cancel: &Cancel,
    ) -> Result<reqwest::Response, Problem> {
        let response = unless_cancelled(request.bearer_auth(self.key.as_str()).send(), cancel)
            .await?
            .map_err(|_| Problem::Network)?;
        let status = response.status().as_u16();
        if status == 200 {
            return Ok(response);
        }
        let error = read_json(response, cancel).await.unwrap_or(Value::Null);
        Err(problem(status, error["error"]["code"].as_str()))
    }
}

fn problem(status: u16, code: Option<&str>) -> Problem {
    match (status, code) {
        (_, Some("insufficient_quota" | "billing_hard_limit_reached")) | (402, _) => Problem::Quota,
        (_, Some("context_length_exceeded")) | (413, _) => Problem::TooLong,
        (_, Some("model_not_found")) | (404, _) => Problem::ModelMissing,
        (_, Some("rate_limit_exceeded")) | (429, _) => Problem::RateLimited,
        (401 | 403, _) => Problem::KeyRefused,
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
    json!({
        "model": request.model,
        "instructions": request.system,
        "input": input,
        "tools": tools,
        "max_output_tokens": MAX_OUTPUT,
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

impl Provider for Openai {
    fn respond(
        &self,
        request: &Request<'_>,
        on_text: &mut dyn FnMut(&str),
        cancel: &Cancel,
    ) -> Result<Reply, Problem> {
        tauri::async_runtime::block_on(async {
            let call = self
                .client
                .post(format!("{}/v1/responses", self.address))
                .json(&body(request));
            let mut lines = Lines::new(self.send(call, cancel).await?);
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
                        return Err(problem(0, event["response"]["error"]["code"].as_str()));
                    }
                    Some("error") => return Err(problem(0, event["code"].as_str())),
                    _ => {}
                }
            }
            Err(Problem::Network)
        })
    }

    fn models(&self, cancel: &Cancel) -> Result<Vec<Model>, Problem> {
        tauri::async_runtime::block_on(async {
            let call = self.client.get(format!("{}/v1/models", self.address));
            let list = read_json(self.send(call, cancel).await?, cancel).await?;
            let mut models: Vec<_> = list["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|model| Some((model["created"].as_i64(), model["id"].as_str()?)))
                .filter(|(_, id)| {
                    id.starts_with("gpt-") && !OTHER_USES.iter().any(|other| id.contains(other))
                })
                .collect();
            models.sort_by(|a, b| b.cmp(a));
            Ok(models
                .into_iter()
                .map(|(_, id)| Model {
                    id: id.into(),
                    name: id.into(),
                    tools: None,
                })
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{exchange, serve, Exchange};
    use super::*;

    fn client(address: String) -> Openai {
        Openai {
            client: http(true).unwrap(),
            address,
            key: Zeroizing::new("chave-de-teste".into()),
        }
    }

    fn respond(client: &Openai, messages: &[Body]) -> Result<Reply, Problem> {
        let request = Request {
            model: "m",
            system: "s",
            tools: &json!([]),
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
        assert!(first.head.contains("authorization: Bearer chave-de-teste"));
        let sent: Value = serde_json::from_str(&first.body).unwrap();
        assert_eq!(sent["store"], false);

        respond(&client, &exchange(reply.native)).unwrap();
        let sent: Value = serde_json::from_str(&seen.recv().unwrap().body).unwrap();
        assert_eq!(sent["input"][1], reasoning);
        assert_eq!(sent["input"][2]["call_id"], "c9");
        assert_eq!(sent["input"][3]["type"], "function_call_output");
    }

    #[test]
    fn failures_say_whether_it_is_the_key_the_quota_or_the_pace() {
        let error = |code: &str| json!({ "error": { "code": code } }).to_string();
        let (address, _seen) = serve(vec![
            Exchange::new(401, &error("invalid_api_key")),
            Exchange::new(429, &error("insufficient_quota")),
            Exchange::new(429, &error("rate_limit_exceeded")),
            Exchange::new(400, &error("context_length_exceeded")),
            Exchange::new(503, "fora do ar"),
        ]);
        let client = client(address);
        for expected in [
            Problem::KeyRefused,
            Problem::Quota,
            Problem::RateLimited,
            Problem::TooLong,
            Problem::Overloaded,
        ] {
            assert_eq!(respond(&client, &exchange(None)).err(), Some(expected));
        }
    }
}
