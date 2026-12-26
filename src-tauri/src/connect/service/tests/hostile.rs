//! Entrada malformada: bytes ao acaso, mensagens cortadas ou trocadas e valores absurdos. Nada pode
//! derrubar o serviço, virar confiança ou ocupar memória sem limite.

use std::io::Write;
use std::net::TcpStream;

use serde_json::{json, Value};

use super::*;
use crate::{
    games::wire::Library,
    remote::wire::{self, Message},
    storage::report::Report,
    workspace::wire as spaces,
};

/// Sorteio repetível: a mesma falha volta na mesma rodada.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    fn bytes(&mut self, size: usize) -> Vec<u8> {
        (0..size).map(|_| self.roll(256) as u8).collect()
    }

    /// Uma mensagem válida com cortes, trocas, repetições e números enormes.
    fn spoil(&mut self, valid: &[u8]) -> Vec<u8> {
        const PIECES: &[&[u8]] = &[
            b"-1",
            b"18446744073709551616",
            b"1e999",
            b"null",
            b"[]",
            b"{}",
            b"\"\\u0000\"",
            b"\"../../x\"",
            b"\xff\xfe",
            b",",
        ];
        let mut data = valid.to_vec();
        for _ in 0..=self.roll(4) {
            let at = self.roll(data.len());
            match self.roll(5) {
                0 => data.truncate(at),
                1 if !data.is_empty() => data[at] ^= 1 << self.roll(8),
                2 => {
                    let end = (at + self.roll(24)).min(data.len());
                    data.drain(at..end);
                }
                3 => {
                    let piece = PIECES[self.roll(PIECES.len())];
                    let end = (at + self.roll(6)).min(data.len());
                    data.splice(at..end, piece.iter().copied());
                }
                _ => {
                    let end = (at + self.roll(64)).min(data.len());
                    let again = data[at..end].to_vec();
                    data.splice(at..at, again);
                }
            }
        }
        data
    }
}

fn samples() -> Vec<Value> {
    let hello = json!({ "installation": Uuid::new_v4().to_string(), "name": "PC", "port": 4321 });
    let request = |operation: Value| {
        json!({ "version": 1, "id": Uuid::new_v4().to_string(),
                "body": { "from": hello, "operation": operation } })
    };
    vec![
        request(json!({ "kind": "pair" })),
        request(json!({ "kind": "presence" })),
        request(json!({ "kind": "transfer", "name": "a.txt", "size": 10 })),
        request(
            json!({ "kind": "deliver", "offer": Uuid::new_v4().to_string(), "title": "a", "items": 1, "size": 1 }),
        ),
        request(
            json!({ "kind": "remote", "ask": { "control": true, "audio": false, "resume": null } }),
        ),
        request(json!({ "kind": "routeOffer", "endpoint": "10.0.0.2:4000" })),
        request(json!({ "kind": "bridgeWake", "target": "x", "issued_at_utc_ms": 1 })),
        json!({ "type": "gesture", "gesture": { "do": "key", "code": "KeyA", "down": true } }),
        json!({ "type": "gesture", "gesture": { "do": "text", "text": "olá" } }),
        json!({ "type": "quality", "quality": { "auto": true, "height": 1080, "fps": 60 } }),
        json!({ "type": "displays", "displays": [{ "id": 1, "width": 10, "height": 10, "primary": true }], "current": 1 }),
        json!({ "kind": "file", "space": "a", "key": "b", "hash": "c", "blocks": ["d"] }),
        json!({ "kind": "list", "files": [], "next": null }),
        json!({ "games": [{ "name": "Jogo", "source": "steam", "sizeBytes": 5 }], "partial": false }),
        json!({ "analyzedAtUtcMs": 1, "disks": [{ "system": true, "total": 5, "free": 2 }], "sizes": {}, "groups": {} }),
        json!({ "protocol": "sync-connect", "version": 1, "name": "PC", "port": 1, "fingerprint": "a".repeat(64) }),
    ]
}

/// Passa os bytes por tudo o que lê mensagens. O que for aceito precisa respeitar os limites.
fn read_everywhere(data: &[u8]) {
    if let Ok(frame) = serde_json::from_slice::<Frame<Request>>(data) {
        if frame.valid() && frame.body.from.valid() {
            assert!(frame.body.from.name.len() <= 96 && frame.body.from.port > 0);
        }
    }
    let _ = serde_json::from_slice::<Frame<Reply>>(data).map(|frame| frame.valid());
    if let Ok(found) = serde_json::from_slice::<Announcement>(data) {
        assert!(!found.valid() || found.fingerprint.len() == 64);
    }
    if let Some(Message::Gesture {
        gesture: wire::Gesture::Text { text },
    }) = Message::parse(data)
    {
        assert!(text.chars().count() <= 64 && !text.chars().any(char::is_control));
    }
    let mut packet = vec![wire::NOTICE; wire::HEADER];
    let _ = wire::read_notice(data);
    packet.extend(data);
    let _ = wire::read_notice(&packet);
    let _ = serde_json::from_slice::<spaces::Ask>(data);
    let _ = serde_json::from_slice::<spaces::Answer>(data);
    let _ = serde_json::from_slice::<Library>(data).map(|library| library.plausible());
    let _ = serde_json::from_slice::<Report>(data).map(|report| report.plausible(1));
}

#[test]
fn no_message_reader_breaks_with_malformed_input() {
    let mut dice = Dice(0x5eed_cafe_f00d);
    let valid: Vec<_> = samples()
        .iter()
        .map(|sample| serde_json::to_vec(sample).unwrap())
        .collect();
    for data in &valid {
        read_everywhere(data);
    }
    for _ in 0..20_000 {
        let base = &valid[dice.roll(valid.len())];
        let data = dice.spoil(base);
        read_everywhere(&data);
    }
    for _ in 0..2_000 {
        let size = dice.roll(300);
        read_everywhere(&dice.bytes(size));
    }
    // Aninhamento que esgotaria a pilha de um leitor sem limite.
    for open in ["[", "{\"a\":", "{\"$serde_json::private::RawValue\":"] {
        read_everywhere(open.repeat(100_000).as_bytes());
    }
}

/// Um desconhecido na rede manda lixo antes do TLS. Um par de verdade manda lixo depois dele.
#[test]
fn hostile_bytes_do_not_stop_the_service_or_grant_trust() {
    let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let a = isolated_peer(folders[0].path(), "PC");
    let b = isolated_peer(folders[1].path(), "Mac");
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    let address: SocketAddr = a.status().unwrap().address.unwrap().parse().unwrap();
    let mut dice = Dice(0xbad_c0de);

    for _ in 0..12 {
        let mut stream = TcpStream::connect(address).unwrap();
        let size = 1 + dice.roll(4_000);
        let _ = stream.write_all(&dice.bytes(size));
    }

    let tls = b.state().unwrap().running.clone().unwrap();
    let dial = || {
        // As vagas ocupadas pelo lixo acima são devolvidas aos poucos.
        wait_for(|| tls.tls.dial(address, Some(&a_key)).ok())
    };
    let hello = &tls.hello;
    let body = |operation: Value| {
        json!({ "version": 1, "id": Uuid::new_v4().to_string(),
                "body": { "from": hello, "operation": operation } })
    };
    let mut hostile: Vec<Vec<u8>> = [
        body(json!({ "kind": "shell", "command": "ls" })),
        body(json!({ "kind": "transfer", "name": "../../fora.txt", "size": u64::MAX })),
        body(json!({ "kind": "deliver", "offer": "x", "title": "", "items": u32::MAX, "size": 0 })),
        body(json!({ "kind": "pull", "cursor": {} })),
        body(json!({ "kind": "bridgeWake", "target": "x", "issued_at_utc_ms": i64::MIN })),
        body(json!({ "kind": "routeOffer", "endpoint": "8.8.8.8:53" })),
        body(json!({ "kind": "internet", "address": ["a", "b"] })),
        body(json!({ "kind": "remoteStream", "session": "x" })),
        body(json!({ "kind": "requestFile", "entity": "x", "revision": i64::MAX })),
        json!({ "version": 1 }),
    ]
    .iter()
    .map(|value| serde_json::to_vec(value).unwrap())
    .collect();
    let presence = serde_json::to_vec(&body(json!({ "kind": "presence" }))).unwrap();
    hostile.extend((0..20).map(|_| dice.spoil(&presence)));
    hostile.push(vec![0xff; 180 * 1024]);
    for data in hostile.iter().filter(|data| !data.is_empty()) {
        let mut channel = dial();
        channel.send_bytes(data).unwrap();
        // Uma recusa ou o fim da conversa. Nunca uma autorização.
        let answer = channel.receive::<Value>(Some(Duration::from_secs(4)));
        if let Ok(answer) = answer {
            let kind = answer["body"]["kind"].as_str().unwrap_or_default();
            let started = answer["body"]["answer"]["result"] == "started";
            assert!(
                !started && !matches!(kind, "pairReady" | "shared" | "transferSaved"),
                "{answer} para {}",
                String::from_utf8_lossy(data)
            );
        }
    }

    // Um pânico numa das conversas deixaria o estado preso. O par continua o mesmo e responde.
    let status = a.status().unwrap();
    assert_eq!(status.peers.len(), 1);
    assert_eq!(status.peers[0].fingerprint, b_key);
    let id = Uuid::new_v4().to_string();
    let mut channel = dial();
    let operation = Operation::Presence;
    let from = hello.clone();
    channel
        .send(&Frame::new(id.clone(), Request { from, operation }))
        .unwrap();
    let answer: Frame<Reply> = channel.receive(None).unwrap();
    assert!(answer.matches(&id) && matches!(answer.body, Reply::Presence { .. }));
    assert!(!folders[0]
        .path()
        .parent()
        .unwrap()
        .join("fora.txt")
        .exists());
    a.stop(true).unwrap();
    b.stop(true).unwrap();
}
