use serde::Serialize;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

pub const DDP_PORT: u16 = 9302;
const DDP_VERSION: &str = "00030010";
const KEYRING_SERVICE: &str = "com.sync.desktop.ps5";
const KEYRING_ACCOUNT: &str = "ps5-user-credential";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ps5PowerState {
    Awake,
    Standby,
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ps5ProbeResult {
    pub ip: String,
    pub state: Ps5PowerState,
    pub host_name: Option<String>,
    pub host_id: Option<String>,
    pub running_app: Option<String>,
}

pub fn validate_ps5_ip(value: &str) -> Result<Ipv4Addr, String> {
    let addr: Ipv4Addr = value
        .trim()
        .parse()
        .map_err(|_| "Informe um endereço IPv4 válido para o PS5.".to_owned())?;
    if !addr.is_private() || addr.is_broadcast() {
        return Err("Use o IP local do PS5 na sua rede (ex: 192.168.1.50).".into());
    }
    Ok(addr)
}

pub fn validate_credential(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(
            "A credencial do PS5 deve ter entre 1 e 128 caracteres visíveis sem espaços.".into(),
        );
    }
    Ok(trimmed.to_owned())
}

pub fn build_search_packet() -> String {
    format!("SRCH * HTTP/1.1\r\ndevice-discovery-protocol-version:{DDP_VERSION}\r\n\r\n")
}

pub fn build_wakeup_packet(credential: &str) -> Result<String, String> {
    let clean = validate_credential(credential)?;
    Ok(format!(
        "WAKEUP * HTTP/1.1\r\nclient-type:vr\r\nauth-type:R\r\nuser-credential:{clean}\r\ndevice-discovery-protocol-version:{DDP_VERSION}\r\n\r\n"
    ))
}

pub fn parse_ddp_response(raw: &str, ip: &str) -> Option<Ps5ProbeResult> {
    let mut lines = raw.lines();
    let status_line = lines.next()?.trim();
    let state = if status_line.contains(" 200 ") || status_line.ends_with(" 200") {
        Ps5PowerState::Awake
    } else if status_line.contains(" 620 ") || status_line.ends_with(" 620") {
        Ps5PowerState::Standby
    } else {
        return None;
    };

    let mut host_name = None;
    let mut host_id = None;
    let mut host_type = None;
    let mut running_app = None;

    for line in lines {
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let val = val.trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "host-name" => host_name = Some(val.to_owned()),
            "host-id" => host_id = Some(val.to_owned()),
            "host-type" => host_type = Some(val.to_owned()),
            "running-app-name" => running_app = Some(val.to_owned()),
            _ => {}
        }
    }

    if let Some(ht) = host_type {
        if !ht.to_ascii_uppercase().contains("PS5") && !ht.to_ascii_uppercase().contains("PS4") {
            return None;
        }
    }

    Some(Ps5ProbeResult {
        ip: ip.to_owned(),
        state,
        host_name,
        host_id,
        running_app,
    })
}

fn keyring_entry() -> Result<keyring::Entry, String> {
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    return Err("Cofre de credenciais indisponível neste sistema.".into());
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|_| "Não foi possível acessar o cofre de credenciais do sistema.".into())
}

pub fn save_credential(credential: &str) -> Result<(), String> {
    let clean = validate_credential(credential)?;
    keyring_entry()?
        .set_password(&clean)
        .map_err(|_| "Não foi possível salvar a credencial do PS5 no cofre.".into())
}

pub fn load_credential() -> Result<Option<String>, String> {
    match keyring_entry()?.get_password() {
        Ok(value) => Ok(Some(validate_credential(&value)?)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("Não foi possível ler a credencial do PS5 no cofre.".into()),
    }
}

pub fn has_credential() -> bool {
    matches!(load_credential(), Ok(Some(_)))
}

pub fn clear_credential() -> Result<(), String> {
    match keyring_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Não foi possível remover a credencial do PS5.".into()),
    }
}

pub fn probe(ip: &str) -> Ps5ProbeResult {
    let offline = Ps5ProbeResult {
        ip: ip.to_owned(),
        state: Ps5PowerState::Offline,
        host_name: None,
        host_id: None,
        running_app: None,
    };
    let Ok(addr) = validate_ps5_ip(ip) else {
        return offline;
    };
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return offline;
    };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(600)));
    let packet = build_search_packet();
    if socket.send_to(packet.as_bytes(), (addr, DDP_PORT)).is_err() {
        return offline;
    }
    let mut buf = [0u8; 2048];
    let Ok((len, _)) = socket.recv_from(&mut buf) else {
        return offline;
    };
    let text = String::from_utf8_lossy(&buf[..len]);
    parse_ddp_response(&text, ip).unwrap_or(offline)
}

pub fn discover() -> Result<Vec<Ps5ProbeResult>, String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|_| "Não foi possível abrir socket UDP para buscar o PS5.".to_owned())?;
    socket
        .set_broadcast(true)
        .map_err(|_| "Não foi possível ativar broadcast UDP.".to_owned())?;
    socket
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| "Não foi possível configurar timeout de busca.".to_owned())?;

    let packet = build_search_packet();
    socket
        .send_to(packet.as_bytes(), SocketAddrV4::new(Ipv4Addr::BROADCAST, DDP_PORT))
        .map_err(|_| "Falha ao enviar pacote de descoberta na rede local.".to_owned())?;

    let deadline = Instant::now() + Duration::from_millis(900);
    let mut found = Vec::new();
    let mut buf = [0u8; 2048];

    while Instant::now() < deadline {
        match socket.recv_from(&mut buf) {
            Ok((len, src)) => {
                let ip = src.ip().to_string();
                if found.iter().any(|item: &Ps5ProbeResult| item.ip == ip) {
                    continue;
                }
                let text = String::from_utf8_lossy(&buf[..len]);
                if let Some(parsed) = parse_ddp_response(&text, &ip) {
                    found.push(parsed);
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    Ok(found)
}

pub fn wake(ip: &str) -> Result<(), String> {
    let addr = validate_ps5_ip(ip)?;

    // Confirm the PS5 is reachable and in standby before sending the wake packet.
    let status = probe(ip);
    match status.state {
        Ps5PowerState::Awake => return Ok(()),
        Ps5PowerState::Offline => {
            return Err(
                "O PS5 não respondeu na rede. Verifique se ele está em Modo Repouso (não desligado) e conectado ao Wi-Fi.".into(),
            );
        }
        Ps5PowerState::Standby => {}
    }

    let credential = load_credential()?.ok_or(
        "Configure a credencial do PS5 (Account ID / user-credential) antes de ligar pela rede.",
    )?;
    let packet = build_wakeup_packet(&credential)?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| format!("Erro ao abrir socket UDP: {e}"))?;

    // UDP is unreliable and the PS5 in standby may miss the first packet.
    // Send multiple times with a short delay, matching the behaviour of
    // established tools like ps5-waker and Chiaki.
    let mut last_err = None;
    for i in 0..3 {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(300));
        }
        match socket.send_to(packet.as_bytes(), (addr, DDP_PORT)) {
            Ok(_) => last_err = None,
            Err(e) => last_err = Some(format!("Falha ao enviar comando WAKEUP para o PS5: {e}")),
        }
    }
    if let Some(err) = last_err {
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_awake_and_standby_ps5_responses() {
        let awake = "HTTP/1.1 200 Ok\r\nhost-id:123456\r\nhost-type:PS5\r\nhost-name:PS5-Sala\r\nrunning-app-name:Astro Bot\r\n\r\n";
        let parsed = parse_ddp_response(awake, "192.168.1.50").unwrap();
        assert_eq!(parsed.state, Ps5PowerState::Awake);
        assert_eq!(parsed.host_name.as_deref(), Some("PS5-Sala"));
        assert_eq!(parsed.running_app.as_deref(), Some("Astro Bot"));

        let standby = "HTTP/1.1 620 Server Standby\r\nhost-id:123456\r\nhost-type:PS5\r\nhost-name:PS5-Sala\r\n\r\n";
        let parsed_standby = parse_ddp_response(standby, "192.168.1.50").unwrap();
        assert_eq!(parsed_standby.state, Ps5PowerState::Standby);
    }

    #[test]
    fn rejects_invalid_ps5_ips_and_credentials() {
        assert!(validate_ps5_ip("192.168.1.40").is_ok());
        assert!(validate_ps5_ip("8.8.8.8").is_err());
        assert!(validate_ps5_ip("127.0.0.1").is_err());
        assert!(validate_ps5_ip("255.255.255.255").is_err());

        assert!(build_wakeup_packet("").is_err());
        assert!(build_wakeup_packet("bad\r\ninjection").is_err());
        let pkt = build_wakeup_packet("ABC123==").unwrap();
        assert!(pkt.contains("WAKEUP * HTTP/1.1"));
        assert!(pkt.contains("user-credential:ABC123=="));
        assert!(pkt.contains("device-discovery-protocol-version:00030010"));
    }
}
