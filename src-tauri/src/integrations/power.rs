use super::network::Link;
use serde::Serialize;
use std::net::{Ipv4Addr, UdpSocket};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WakeRoute {
    LocalLink,
    LocalBroadcast,
    Unknown,
    NoLocalLink,
}

impl WakeRoute {
    pub fn message(self) -> &'static str {
        match self {
            Self::LocalLink => "O endereço do despertar corresponde a uma interface da rede atual.",
            Self::LocalBroadcast => "O pacote fica na rede ligada a este computador. A rede de destino ainda precisa ser confirmada.",
            Self::Unknown => "Não foi possível verificar a rede para esse endereço. Reconecte-se à rede do destino e atualize a verificação.",
            Self::NoLocalLink => "O endereço do despertar não pertence a uma rede local detectada. Na outra rede, use um equipamento autorizado na rede de casa.",
        }
    }
}

fn route(address: Ipv4Addr, interfaces: Option<&[(Ipv4Addr, u8)]>) -> (WakeRoute, Ipv4Addr) {
    if address.is_broadcast() {
        return (WakeRoute::LocalBroadcast, Ipv4Addr::UNSPECIFIED);
    }
    let Some(interfaces) = interfaces else {
        return (WakeRoute::Unknown, Ipv4Addr::UNSPECIFIED);
    };
    let best = interfaces
        .iter()
        .filter(|(ip, bits)| {
            if !(1..=31).contains(bits) || ip.is_unspecified() || ip.is_loopback() {
                return false;
            }
            let mask = u32::MAX << (32 - bits);
            u32::from(*ip) & mask == u32::from(address) & mask
        })
        .max_by_key(|(_, bits)| *bits);
    best.map_or(
        (WakeRoute::NoLocalLink, Ipv4Addr::UNSPECIFIED),
        |(ip, _)| (WakeRoute::LocalLink, *ip),
    )
}

pub fn wake_route(broadcast: &str) -> Result<WakeRoute, String> {
    let address = wake_destination(broadcast)?;
    Ok(route(address, super::network::ipv4_interfaces().as_deref()).0)
}
fn magic_packet(mac: &str) -> Result<[u8; 102], String> {
    let separator = if mac.contains(':') { ':' } else { '-' };
    let parts: Vec<_> = mac.split(separator).collect();
    if parts.len() != 6 || parts.iter().any(|part| part.len() != 2) {
        return Err("Informe um MAC com seis pares hexadecimais.".into());
    }
    let mut address = [0u8; 6];
    for (index, part) in parts.iter().enumerate() {
        address[index] = u8::from_str_radix(part, 16).map_err(|_| "MAC inválido.")?;
    }
    if address == [0; 6] || address[0] & 1 != 0 {
        return Err("Informe o MAC individual da placa de rede.".into());
    }
    let mut packet = [0xff; 102];
    for chunk in packet[6..].chunks_mut(6) {
        chunk.copy_from_slice(&address);
    }
    Ok(packet)
}

fn wake_destination(value: &str) -> Result<Ipv4Addr, String> {
    let address: Ipv4Addr = value.parse().map_err(|_| "Endereço IPv4 inválido.")?;
    if !address.is_private() && !address.is_broadcast() {
        return Err("Use o broadcast da sua rede local.".into());
    }
    Ok(address)
}

pub fn validate_wake(mac: &str, broadcast: &str) -> Result<(), String> {
    magic_packet(mac)?;
    wake_destination(broadcast)?;
    Ok(())
}

pub fn wake(mac: &str, broadcast: &str) -> Result<(), String> {
    let packet = magic_packet(mac)?;
    let target = wake_destination(broadcast)?;

    let (eligibility, source) = route(target, super::network::ipv4_interfaces().as_deref());
    if matches!(eligibility, WakeRoute::NoLocalLink | WakeRoute::Unknown) {
        return Err(eligibility.message().into());
    }
    send(&packet, target, source)
}

fn send(packet: &[u8; 102], target: Ipv4Addr, source: Ipv4Addr) -> Result<(), String> {
    let socket = UdpSocket::bind((source, 0))
        .map_err(|_| "Não foi possível preparar o despertar na rede atual.")?;
    socket
        .set_broadcast(true)
        .map_err(|_| "A rede atual não aceitou o envio de despertar.")?;
    socket
        .send_to(packet, (target, 9))
        .map_err(|_| "Não foi possível enviar o pacote de despertar nesta rede.")?;
    Ok::<_, String>(())
}

pub(crate) fn bridge_destination(mac: &str, broadcast: &str) -> Result<Ipv4Addr, String> {
    magic_packet(mac)?;
    let target = wake_destination(broadcast)?;
    if target.is_broadcast() {
        return Err("Informe o endereço de broadcast específico da rede de destino.".into());
    }
    Ok(target)
}

/// Por onde o Bridge envia o pacote até a rede do destino.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BridgePath {
    Source(Ipv4Addr),
    /// Cabo e Wi-Fi na mesma rede, sem uma escolha salva que resolva.
    Ambiguous,
    Missing,
}

fn bridge_interface(target: Ipv4Addr, links: &[Link], preferred: Option<&str>) -> BridgePath {
    let target = u32::from(target);
    let matching: Vec<_> = links
        .iter()
        .filter(|link| {
            super::network::prefix_mask(link.bits).is_some_and(|mask| {
                link.bits < 31 && link.ip.is_private() && u32::from(link.ip) | !mask == target
            })
        })
        .collect();
    match matching.as_slice() {
        [] => BridgePath::Missing,
        [first, rest @ ..] if rest.iter().all(|link| link.ip == first.ip) => {
            BridgePath::Source(first.ip)
        }
        _ => matching
            .iter()
            .find(|link| !link.id.is_empty() && preferred == Some(link.id.as_str()))
            .map_or(BridgePath::Ambiguous, |link| BridgePath::Source(link.ip)),
    }
}

pub(crate) fn bridge_path(target: Ipv4Addr, preferred: Option<&str>) -> BridgePath {
    super::network::lan_links().map_or(BridgePath::Missing, |links| {
        bridge_interface(target, &links, preferred)
    })
}

pub(crate) fn wake_from_bridge(
    mac: &str,
    target: Ipv4Addr,
    source: Ipv4Addr,
) -> Result<(), String> {
    send(&magic_packet(mac)?, target, source)
}

pub fn shutdown_local(confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("O desligamento exige confirmação.".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let system_root = std::env::var_os("SystemRoot").ok_or("Windows não localizado.")?;
        let output = std::process::Command::new(
            std::path::PathBuf::from(system_root)
                .join("System32")
                .join("shutdown.exe"),
        )
        .args(["/s", "/t", "0"])
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("O Windows não aceitou o desligamento.".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    Err("Desligamento local disponível apenas no Windows nesta etapa.".into())
}

#[cfg(windows)]
fn sleep() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, LUID},
        Security::{
            AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES,
            SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
        },
        System::{
            Power::SetSuspendState,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };
    let name: Vec<u16> = "SeShutdownPrivilege\0".encode_utf16().collect();
    // O Windows só suspende a pedido de um processo com este privilégio ligado.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) != 0
        {
            let mut id = LUID {
                LowPart: 0,
                HighPart: 0,
            };
            if LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut id) != 0 {
                let wanted = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES {
                        Luid: id,
                        Attributes: SE_PRIVILEGE_ENABLED,
                    }],
                };
                AdjustTokenPrivileges(
                    token,
                    0,
                    &wanted,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
            }
            CloseHandle(token);
        }
        SetSuspendState(false, false, false)
    }
}

#[cfg(target_os = "macos")]
fn sleep() -> bool {
    std::process::Command::new("/usr/bin/pmset")
        .arg("sleepnow")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn sleep() -> bool {
    false
}

/// Pede a suspensão. A chamada do Windows só volta quando o computador acorda, então uma resposta
/// que não veio logo quer dizer que o pedido foi aceito.
pub(crate) fn suspend_local() -> Result<(), String> {
    let (sender, answer) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("sync-suspend".into())
        .spawn(move || sender.send(sleep()))
        .map_err(|_| "Não foi possível pedir a suspensão.")?;
    match answer.recv_timeout(std::time::Duration::from_secs(3)) {
        Ok(false) => Err("O sistema não aceitou a suspensão.".into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wol_contains_sync_header_and_sixteen_mac_copies() {
        let packet = magic_packet("02:11:22:33:44:55").unwrap();
        assert_eq!(&packet[..6], &[255; 6]);
        for chunk in packet[6..].chunks(6) {
            assert_eq!(chunk, &[2, 17, 34, 51, 68, 85]);
        }
        assert_eq!(packet, magic_packet("02-11-22-33-44-55").unwrap());
    }

    #[test]
    fn rejects_invalid_or_non_individual_mac_addresses() {
        for mac in [
            "",
            "00:00:00:00:00:00",
            "FF:FF:FF:FF:FF:FF",
            "01:11:22:33:44:55",
            "02:11:22",
            "GG:11:22:33:44:55",
        ] {
            assert!(magic_packet(mac).is_err(), "{mac}");
        }
    }

    #[test]
    fn wake_is_limited_to_local_network_destinations() {
        assert!(wake_destination("192.168.1.255").is_ok());
        assert!(wake_destination("255.255.255.255").is_ok());
        for address in ["127.0.0.1", "8.8.8.8", "example.com", "not-an-ip"] {
            assert!(wake_destination(address).is_err());
        }
    }

    #[test]
    fn route_distinguishes_home_subnet_offsite_and_limited_broadcast() {
        let home = (Ipv4Addr::new(192, 168, 16, 5), 24);
        let remote = (Ipv4Addr::new(192, 168, 33, 5), 24);
        let target = Ipv4Addr::new(192, 168, 16, 255);
        assert_eq!(
            route(target, Some(&[home, remote])),
            (WakeRoute::LocalLink, home.0)
        );
        assert_eq!(route(target, Some(&[remote])).0, WakeRoute::NoLocalLink);
        assert_eq!(route(target, Some(&[])).0, WakeRoute::NoLocalLink);
        assert_eq!(route(target, None).0, WakeRoute::Unknown);
        assert_eq!(
            route(Ipv4Addr::BROADCAST, Some(&[remote])).0,
            WakeRoute::LocalBroadcast
        );
    }

    #[test]
    fn shutdown_without_confirmation_never_runs() {
        assert!(shutdown_local(false).is_err());
    }

    #[test]
    fn bridge_uses_exact_broadcast_and_rejects_ambiguous_interfaces() {
        let target = Ipv4Addr::new(192, 168, 10, 255);
        let link = |last, bits, id: &str| Link {
            ip: Ipv4Addr::new(192, 168, 10, last),
            bits,
            id: id.into(),
            label: id.into(),
        };
        let (cable, wifi) = (link(10, 24, "cabo"), link(11, 24, "wifi"));
        let both = [cable.clone(), wifi.clone()];
        let find = |links: &[Link], preferred| bridge_interface(target, links, preferred);
        assert_eq!(
            find(std::slice::from_ref(&cable), None),
            BridgePath::Source(cable.ip)
        );
        assert_eq!(find(&both, None), BridgePath::Ambiguous);
        assert_eq!(find(&both, Some("wifi")), BridgePath::Source(wifi.ip));
        assert_eq!(find(&both, Some("outra")), BridgePath::Ambiguous);
        // Com a placa escolhida desligada, a única que resta ainda serve.
        assert_eq!(
            find(std::slice::from_ref(&cable), Some("wifi")),
            BridgePath::Source(cable.ip)
        );
        assert_eq!(
            bridge_interface(cable.ip, std::slice::from_ref(&cable), None),
            BridgePath::Missing
        );
        assert_eq!(find(&[link(10, 16, "cabo")], None), BridgePath::Missing);
        assert!(bridge_destination("02:11:22:33:44:55", "255.255.255.255").is_err());
    }
}
