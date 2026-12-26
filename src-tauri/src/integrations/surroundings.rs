//! Onde o computador está: a rede em uso e a tomada. Só lê o que o sistema já sabe, sem GPS, nome
//! do Wi-Fi ou permissão de localização.

/// A rede reconhecida pelo roteador dela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Chave da rede, que não revela o endereço do roteador na tela nem nos arquivos.
    At(String),
    /// Nenhuma rede com roteador.
    Nowhere,
    /// Há uma rede, mas o roteador não pôde ser reconhecido, como acontece com algumas VPNs.
    Unknown,
}

fn key(mac: [u8; 6]) -> Place {
    // Zeros e difusão não identificam um roteador.
    if mac == [0; 6] || mac[0] & 1 != 0 {
        return Place::Unknown;
    }
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        &[b"sync-network:".as_slice(), &mac].concat(),
    );
    Place::At(
        digest
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

/// O macOS escreve os pares sem o zero à esquerda.
#[cfg(any(target_os = "macos", test))]
fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let mut mac = [0; 6];
    let mut parts = text.split(':');
    for byte in &mut mac {
        let part = parts.next().filter(|part| (1..=2).contains(&part.len()))?;
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(mac)
}

#[cfg(any(target_os = "macos", test))]
fn gateway(route: &str) -> Option<std::net::Ipv4Addr> {
    route
        .lines()
        .find_map(|line| line.trim().strip_prefix("gateway:")?.trim().parse().ok())
}

#[cfg(any(target_os = "macos", test))]
fn neighbour(arp: &str) -> Option<[u8; 6]> {
    arp.lines()
        .find_map(|line| parse_mac(line.split(" at ").nth(1)?.split_whitespace().next()?))
}

#[cfg(target_os = "macos")]
fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()
}

#[cfg(target_os = "macos")]
pub(crate) fn place() -> Place {
    let Some(route) = ask("/sbin/route", &["-n", "get", "default"]) else {
        return Place::Unknown;
    };
    let Some(router) = gateway(&route) else {
        // Sem rota padrão não há rede. Uma VPN tem rota, mas sem roteador.
        return if route.contains("interface:") {
            Place::Unknown
        } else {
            Place::Nowhere
        };
    };
    for attempt in 0..4 {
        if let Some(mac) = ask("/usr/sbin/arp", &["-n", &router.to_string()])
            .as_deref()
            .and_then(neighbour)
        {
            return key(mac);
        }
        if attempt == 0 {
            // Um pacote vazio faz o sistema perguntar o endereço físico do roteador.
            if let Ok(socket) = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0)) {
                let _ = socket.send_to(&[], (router, 9));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Place::Unknown
}

#[cfg(windows)]
pub(crate) fn place() -> Place {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetBestRoute, SendARP, MIB_IPFORWARDROW,
    };
    let mut route: MIB_IPFORWARDROW = unsafe { std::mem::zeroed() };
    // Um destino público só serve para achar a rota padrão. Nada é enviado a ele.
    let anywhere = u32::from_ne_bytes([1, 1, 1, 1]);
    if unsafe { GetBestRoute(anywhere, 0, &mut route) } != 0 || route.dwForwardNextHop == 0 {
        return if super::network::ipv4_interfaces().is_some_and(|links| links.is_empty()) {
            Place::Nowhere
        } else {
            Place::Unknown
        };
    }
    let (mut mac, mut length) = ([0u8; 8], 8u32);
    let result = unsafe {
        SendARP(
            route.dwForwardNextHop,
            0,
            mac.as_mut_ptr().cast(),
            &mut length,
        )
    };
    match <[u8; 6]>::try_from(&mac[..6]) {
        Ok(mac) if result == 0 && length == 6 => key(mac),
        _ => Place::Unknown,
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn place() -> Place {
    Place::Unknown
}

/// Se o computador está na tomada. Um computador sem bateria está sempre.
#[cfg(target_os = "macos")]
pub(crate) fn plugged() -> Option<bool> {
    source(&ask("/usr/bin/pmset", &["-g", "ps"])?)
}

#[cfg(any(target_os = "macos", test))]
fn source(status: &str) -> Option<bool> {
    let line = status.lines().next()?;
    if line.contains("'AC Power'") {
        Some(true)
    } else if line.contains("'Battery Power'") || line.contains("'UPS Power'") {
        Some(false)
    } else {
        None
    }
}

#[cfg(windows)]
pub(crate) fn plugged() -> Option<bool> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    match status.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn plugged() -> Option<bool> {
    let supplies: Vec<_> = std::fs::read_dir("/sys/class/power_supply")
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    supply(supplies.iter().map(|path| {
        let read = |name| std::fs::read_to_string(path.join(name)).unwrap_or_default();
        (read("type"), read("online"), read("scope"))
    }))
}

/// Tipo, ligado e alcance de cada fonte. A bateria de um mouse não conta como a do computador.
#[cfg(any(target_os = "linux", test))]
fn supply(supplies: impl Iterator<Item = (String, String, String)>) -> Option<bool> {
    let (mut battery, mut online) = (false, false);
    for (kind, on, scope) in supplies {
        match kind.trim() {
            "Battery" if scope.trim() != "Device" => battery = true,
            "Mains" | "USB" => online |= on.trim() == "1",
            _ => {}
        }
    }
    Some(online || !battery)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_battery_does_not_make_a_desktop_portable() {
        let of = |list: &[(&str, &str, &str)]| {
            supply(list.iter().map(|(kind, on, scope)| {
                (format!("{kind}\n"), format!("{on}\n"), format!("{scope}\n"))
            }))
        };
        assert_eq!(of(&[]), Some(true));
        assert_eq!(of(&[("Battery", "", "Device")]), Some(true));
        assert_eq!(of(&[("Battery", "", ""), ("Mains", "0", "")]), Some(false));
        assert_eq!(
            of(&[("Battery", "", "System"), ("USB", "1", "")]),
            Some(true)
        );
    }

    #[test]
    fn reads_the_router_and_never_keeps_its_address() {
        let route = "   route to: default\ndestination: default\n    gateway: 192.168.0.1\n  interface: en0\n";
        assert_eq!(gateway(route), Some([192, 168, 0, 1].into()));
        assert_eq!(gateway("  interface: utun4\n"), None);
        let mac =
            neighbour("? (192.168.0.1) at 2:11:22:a:44:55 on en0 ifscope [ethernet]\n").unwrap();
        assert_eq!(mac, [2, 0x11, 0x22, 0x0a, 0x44, 0x55]);
        assert_eq!(neighbour("? (192.168.0.1) at (incomplete) on en0\n"), None);
        assert_eq!(neighbour("192.168.0.1 (192.168.0.1) -- no entry\n"), None);
        let Place::At(id) = key(mac) else { panic!() };
        assert_eq!(id.len(), 64);
        assert!(!id.contains("1122"));
        assert_ne!(key(mac), key([2, 0x11, 0x22, 0x0a, 0x44, 0x56]));
        assert_eq!(key([0; 6]), Place::Unknown);
        assert_eq!(key([0xff; 6]), Place::Unknown);
    }

    #[test]
    fn an_unreadable_power_source_is_not_a_guess() {
        assert_eq!(source("Now drawing from 'AC Power'\n"), Some(true));
        assert_eq!(source("Now drawing from 'Battery Power'\n"), Some(false));
        assert_eq!(source("outra coisa"), None);
        assert_eq!(source(""), None);
    }

    /// Só confere que a leitura termina. O resultado depende de onde o teste roda.
    #[test]
    fn reading_the_real_computer_ends() {
        let _ = (place(), plugged());
    }
}
