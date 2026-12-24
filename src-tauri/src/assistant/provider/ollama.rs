//! Modelos locais pelo Ollama. O endereço é fixo neste computador, sem proxy e sem redirecionar.

use serde_json::{json, Map, Value};
use uuid::Uuid;

use super::{
    http, read_json, unless_cancelled, Body, Call, Cancel, Lines, Model, Problem, Provider, Reply,
    Request, Stop, Usage,
};

const ADDRESS: &str = "http://127.0.0.1:11434";
/// O padrão do Ollama corta as mensagens antigas sem avisar. Este tamanho cabe as ferramentas e
/// algumas consultas.
const CONTEXT: i64 = 16_384;
/// Tempo do modelo na memória depois de cada resposta. Cobre as consultas de uma pergunta e
/// devolve a memória logo em seguida.
const KEEP: &str = "60s";

/// Memória deste computador, em bytes.
fn machine_memory() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let (mut value, mut size) = (0_u64, std::mem::size_of::<u64>());
        // O sistema escreve no máximo `size` bytes em `value`.
        let status = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&mut value as *mut u64).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (status == 0 && value > 0).then_some(value)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        memory.dwLength = std::mem::size_of_val(&memory) as u32;
        (unsafe { GlobalMemoryStatusEx(&mut memory) } != 0).then_some(memory.ullTotalPhys)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

/// Com o contexto da conversa, o modelo passa de um terço da memória e concorre com os outros
/// programas abertos.
fn heavy(bytes: u64, memory: u64) -> bool {
    bytes.saturating_mul(5) / 4 > memory / 3
}

pub(super) struct Ollama {
    client: reqwest::Client,
    address: String,
}

impl Ollama {
    pub(super) fn new() -> Result<Self, Problem> {
        Ok(Self {
            client: http(true)?,
            address: ADDRESS.into(),
        })
    }

    async fn send(
        &self,
        request: reqwest::RequestBuilder,
        cancel: &Cancel,
    ) -> Result<reqwest::Response, Problem> {
        let response = unless_cancelled(request.send(), cancel)
            .await?
            .map_err(|_| Problem::LocalUnavailable)?;
        match response.status().as_u16() {
            200 => Ok(response),
            404 => Err(Problem::ModelMissing),
            _ => Err(Problem::Failed),
        }
    }
}

fn body(request: &Request<'_>) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": request.system })];
    for message in request.messages {
        match message {
            Body::User { text, context, .. } => {
                messages.push(json!({ "role": "user", "content": format!("{context}\n\n{text}") }));
            }
            Body::Assistant { text, calls, .. } if !text.is_empty() || !calls.is_empty() => {
                let mut item = json!({ "role": "assistant", "content": text });
                if !calls.is_empty() {
                    item["tool_calls"] = calls
                        .iter()
                        .map(|call| json!({ "function": { "name": call.name, "arguments": call.input } }))
                        .collect();
                }
                messages.push(item);
            }
            Body::Assistant { .. } => {}
            Body::Tools { results } => messages.extend(results.iter().map(|result| {
                json!({ "role": "tool", "tool_name": result.tool, "content": result.content })
            })),
        }
    }
    let mut body = Map::from_iter([
        ("model".to_owned(), json!(request.model)),
        ("messages".to_owned(), Value::Array(messages)),
        ("stream".to_owned(), json!(true)),
        ("options".to_owned(), json!({ "num_ctx": CONTEXT })),
        ("keep_alive".to_owned(), json!(KEEP)),
    ]);
    let tools: Vec<_> = request
        .tools
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| {
            json!({ "type": "function", "function": {
                "name": tool["name"], "description": tool["description"], "parameters": tool["schema"],
            } })
        })
        .collect();
    if !tools.is_empty() {
        body.insert("tools".into(), Value::Array(tools));
    }
    Value::Object(body)
}

/// Alguns modelos escrevem a chamada como texto, em vez de usar o campo próprio. Ela só vale
/// quando é a resposta inteira e cita uma ferramenta oferecida. As checagens são as mesmas.
fn written_calls(text: &str, tools: &Value) -> Vec<Call> {
    let mut inner = text.trim();
    if let Some(fenced) = inner
        .strip_prefix("```")
        .and_then(|text| text.strip_suffix("```"))
    {
        inner = fenced.trim_start_matches("json").trim();
    }
    if !inner.starts_with('{') {
        return Vec::new();
    }
    let known = |name: &str| {
        tools
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
    };
    serde_json::Deserializer::from_str(inner)
        .into_iter::<Value>()
        .map(|value| {
            let value = value.ok()?;
            let name = value["name"].as_str().filter(|name| known(name))?;
            let input = value.get("arguments").filter(|input| input.is_object())?;
            (value.as_object()?.len() == 2).then(|| Call {
                id: Uuid::new_v4().to_string(),
                name: name.to_owned(),
                input: input.clone(),
            })
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// O começo pode ser uma chamada escrita, que não deve piscar na tela como texto.
fn may_be_call(text: &str) -> bool {
    let start = text.trim_start();
    start.is_empty()
        || start.starts_with('{')
        || "```json".starts_with(start)
        || start.starts_with("```json")
}

impl Provider for Ollama {
    fn respond(
        &self,
        request: &Request<'_>,
        on_text: &mut dyn FnMut(&str),
        cancel: &Cancel,
    ) -> Result<Reply, Problem> {
        tauri::async_runtime::block_on(async {
            let call = self
                .client
                .post(format!("{}/api/chat", self.address))
                .json(&body(request));
            let mut lines = Lines::new(self.send(call, cancel).await?);
            let (mut text, mut calls, mut shown) = (String::new(), Vec::new(), 0);
            while let Some(line) = lines.next(cancel).await? {
                if line.is_empty() {
                    continue;
                }
                let part: Value = serde_json::from_str(&line).map_err(|_| Problem::Failed)?;
                if part.get("error").is_some() {
                    return Err(Problem::Failed);
                }
                if let Some(new) = part["message"]["content"]
                    .as_str()
                    .filter(|new| !new.is_empty())
                {
                    text.push_str(new);
                    if !may_be_call(&text) {
                        on_text(&text[shown..]);
                        shown = text.len();
                    }
                }
                for call in part["message"]["tool_calls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    calls.push(Call {
                        id: Uuid::new_v4().to_string(),
                        name: call["function"]["name"]
                            .as_str()
                            .ok_or(Problem::Failed)?
                            .to_owned(),
                        input: call["function"]["arguments"].clone(),
                    });
                }
                if part["done"] == true {
                    if calls.is_empty() {
                        calls = written_calls(&text, request.tools);
                        if !calls.is_empty() {
                            text.clear();
                        } else if shown < text.len() {
                            on_text(&text[shown..]);
                        }
                    }
                    let count = |key: &str| part[key].as_i64().unwrap_or(0);
                    let usage = Usage {
                        input: count("prompt_eval_count"),
                        output: count("eval_count"),
                    };
                    let stop = if part["done_reason"] == "length" {
                        // Sem espaço para a pergunta, o modelo já não vê o começo da conversa.
                        if usage.input >= CONTEXT - 512 {
                            return Err(Problem::TooLong);
                        }
                        Stop::Length
                    } else if calls.is_empty() {
                        Stop::Done
                    } else {
                        Stop::Tools
                    };
                    return Ok(Reply {
                        text,
                        calls,
                        native: None,
                        stop,
                        usage,
                    });
                }
            }
            Err(Problem::Network)
        })
    }

    fn models(&self, cancel: &Cancel) -> Result<Vec<Model>, Problem> {
        tauri::async_runtime::block_on(async {
            let call = self.client.get(format!("{}/api/tags", self.address));
            let list = read_json(self.send(call, cancel).await?, cancel).await?;
            let memory = machine_memory();
            Ok(list["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|model| {
                    let id = model["name"].as_str()?.to_owned();
                    let capabilities = model["capabilities"].as_array();
                    let has =
                        |name: &str| capabilities.map(|list| list.iter().any(|item| item == name));
                    // Modelos de busca por semelhança não conversam.
                    (has("completion") != Some(false)).then(|| Model {
                        name: id.clone(),
                        id,
                        tools: has("tools"),
                        bytes: model["size"].as_u64(),
                        heavy: model["size"]
                            .as_u64()
                            .zip(memory)
                            .is_some_and(|(bytes, memory)| heavy(bytes, memory)),
                    })
                })
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{exchange, serve, Exchange};
    use super::*;

    #[test]
    fn streams_text_and_calls_and_sends_results_back_in_order() {
        let (address, seen) = serve(vec![
            Exchange::new(
                200,
                "{\"message\":{\"content\":\"Vou \"},\"done\":false}\n{\"message\":{\"content\":\"ver.\",\"tool_calls\":[{\"function\":{\"name\":\"list_devices\",\"arguments\":{}}}]},\"done\":false}\n{\"message\":{\"content\":\"\"},\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":30,\"eval_count\":4}\n",
            ),
            Exchange::new(404, "{\"error\":\"model not found\"}"),
        ]);
        let ollama = Ollama {
            client: http(true).unwrap(),
            address,
        };
        let messages = exchange(None);
        let tools = json!([{ "name": "list_devices", "description": "d", "schema": {} }]);
        let request = Request {
            model: "m",
            system: "s",
            tools: &tools,
            messages: &messages,
        };
        let mut streamed = String::new();
        let cancel = Cancel::default();
        let reply = ollama
            .respond(&request, &mut |text| streamed.push_str(text), &cancel)
            .unwrap();
        assert_eq!(
            (streamed.as_str(), reply.text.as_str(), reply.stop),
            ("Vou ver.", "Vou ver.", Stop::Tools)
        );
        assert_eq!(reply.calls[0].name, "list_devices");
        assert_eq!((reply.usage.input, reply.usage.output), (30, 4));
        let sent: Value = serde_json::from_str(&seen.recv().unwrap().body).unwrap();
        let roles: Vec<_> = sent["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["role"].as_str().unwrap())
            .collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool", "user"]);
        assert_eq!(sent["messages"][3]["content"], "resultado");
        assert_eq!(sent["keep_alive"], "60s");
        assert_eq!(sent["tools"][0]["function"]["name"], "list_devices");
        assert!(matches!(
            ollama.respond(&request, &mut |_| {}, &cancel),
            Err(Problem::ModelMissing)
        ));
    }

    #[test]
    fn a_call_written_as_text_counts_only_when_it_is_the_whole_answer() {
        let tools = json!([{ "name": "list_devices" }, { "name": "search_memory" }]);
        let names = |text: &str| -> Vec<String> {
            written_calls(text, &tools)
                .into_iter()
                .map(|call| call.name)
                .collect()
        };
        let call = r#"{"name": "list_devices", "arguments": {}}"#;
        assert_eq!(names(call), ["list_devices"]);
        assert_eq!(names(&format!("```json\n{call}\n```")), ["list_devices"]);
        assert_eq!(names(&format!("{call}\n{call}")).len(), 2);
        for text in [
            &format!("Eu usaria {call}"),
            &format!("{call} e pronto"),
            r#"{"name": "shell", "arguments": {}}"#,
            r#"{"name": "list_devices", "arguments": {}, "approved": true}"#,
            r#"{"name": "list_devices"}"#,
            "```\ncódigo\n```",
        ] {
            assert!(names(text).is_empty(), "{text}");
        }
        assert!(may_be_call("``") && may_be_call("```json\n{") && !may_be_call("```rust"));
    }

    #[test]
    fn a_model_that_would_crowd_this_computer_is_marked() {
        let gb = 1_000_000_000;
        // Os tamanhos de um modelo de 14B, de 7B e de 3B, num computador de 16 GB.
        assert_eq!(
            [9 * gb, 47 * gb / 10, 19 * gb / 10].map(|size| heavy(size, 16 << 30)),
            [true, true, false]
        );
        assert!(machine_memory().is_none_or(|memory| memory > gb));
    }

    #[test]
    fn a_closed_port_means_that_ollama_is_not_running() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let ollama = Ollama {
            client: http(true).unwrap(),
            address: format!("http://127.0.0.1:{port}"),
        };
        assert_eq!(
            ollama.models(&Cancel::default()),
            Err(Problem::LocalUnavailable)
        );
    }
}
