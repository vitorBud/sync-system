//! Um servidor local de respostas prontas, para conferir o que sai e o que é entendido.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc::{channel, Receiver},
    thread,
};

use serde_json::{json, Value};

use super::super::model::{Body, Call, ToolResult, Usage};

pub(in super::super) struct Exchange {
    status: u16,
    body: String,
}

impl Exchange {
    pub(in super::super) fn new(status: u16, body: &str) -> Self {
        Self {
            status,
            body: body.into(),
        }
    }
}

pub(in super::super) struct Seen {
    pub(in super::super) head: String,
    pub(in super::super) body: String,
}

pub(super) fn serve(exchanges: Vec<Exchange>) -> (String, Receiver<Seen>) {
    let mut exchanges = exchanges.into_iter();
    serve_with(move |_| exchanges.next())
}

/// Responde a cada pedido com o que `answer` devolver, até ela não devolver nada.
pub(in super::super) fn serve_with(
    mut answer: impl FnMut(&Seen) -> Option<Exchange> + Send + 'static,
) -> (String, Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sender, seen) = channel();
    thread::spawn(move || loop {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut head, mut length) = (String::new(), 0);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            head.push_str(&line);
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let request = Seen {
            head,
            body: String::from_utf8(body).unwrap(),
        };
        let Some(exchange) = answer(&request) else {
            return;
        };
        let _ = sender.send(request);
        write!(
            stream,
            "HTTP/1.1 {} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            exchange.status,
            exchange.body.len(),
            exchange.body
        )
        .unwrap();
    });
    (address, seen)
}

/// Pergunta, chamada, resultado e outra pergunta. `native` é o que o provedor devolveu antes.
pub(super) fn exchange(native: Option<Value>) -> Vec<Body> {
    let question = |text: &str| Body::User {
        text: text.into(),
        context: "agora".into(),
        offset_minutes: 0,
    };
    let call_id = native
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find_map(|item| {
            item["call_id"]
                .as_str()
                .or(item["id"].as_str().filter(|_| item["type"] == "tool_use"))
        })
        .unwrap_or("c1")
        .to_owned();
    vec![
        question("primeira"),
        Body::Assistant {
            text: "Vou ver.".into(),
            calls: vec![Call {
                id: call_id.clone(),
                name: "list_devices".into(),
                input: json!({}),
            }],
            native,
            problem: None,
            usage: Usage::default(),
        },
        Body::Tools {
            results: vec![ToolResult {
                call_id,
                tool: "list_devices".into(),
                content: "resultado".into(),
                error: false,
                categories: Vec::new(),
                owners: Vec::new(),
                sources: Vec::new(),
                decided: None,
            }],
        },
        question("segunda"),
    ]
}
