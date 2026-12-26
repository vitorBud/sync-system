use std::net::Ipv4Addr;

pub(crate) fn prefix_mask(bits: u8) -> Option<u32> {
    (1..=31).contains(&bits).then(|| u32::MAX << (32 - bits))
}

pub(crate) fn same_link(source: Ipv4Addr, destination: Ipv4Addr) -> bool {
    ipv4_interfaces().is_some_and(|links| {
        links.into_iter().any(|(ip, bits)| {
            ip == source
                && prefix_mask(bits)
                    .is_some_and(|mask| u32::from(ip) & mask == u32::from(destination) & mask)
        })
    })
}

/// Se um destino pertence à rede local de alguma placa deste computador.
pub(crate) fn on_lan(destination: Ipv4Addr) -> bool {
    ipv4_interfaces().is_some_and(|links| contains(&links, destination))
}

fn contains(links: &[(Ipv4Addr, u8)], destination: Ipv4Addr) -> bool {
    links.iter().any(|(ip, bits)| {
        prefix_mask(*bits)
            .is_some_and(|mask| u32::from(*ip) & mask == u32::from(destination) & mask)
    })
}

/// Adaptadores de VPN que se apresentam ao sistema como uma placa de rede comum.
fn tunnel_name(name: &str) -> bool {
    const KNOWN: [&str; 14] = [
        "wireguard",
        "wintun",
        "tailscale",
        "tap-windows",
        "tap adapter",
        "tap-nordvpn",
        "openvpn",
        "zerotier",
        "hamachi",
        "radmin vpn",
        "netbird",
        "anyconnect",
        "fortinet",
        "vpn",
    ];
    let name = name.to_lowercase();
    KNOWN.iter().any(|known| name.contains(known))
        // Nomes de interface no macOS. O ZeroTier usa `feth`.
        || ["utun", "tun", "tap", "ppp", "ipsec", "feth", "wg"]
            .iter()
            .any(|prefix| {
                name.strip_prefix(prefix)
                    .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            })
}

/// Uma placa com o endereço dela. `id` não muda com o IP nem com a rede.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) ip: Ipv4Addr,
    pub(crate) bits: u8,
    pub(crate) id: String,
    pub(crate) label: String,
}

pub(crate) fn lan_links() -> Option<Vec<Link>> {
    interfaces(true)
}

pub(crate) fn ipv4_interfaces() -> Option<Vec<(Ipv4Addr, u8)>> {
    addresses(interfaces(true)?)
}

pub(crate) fn active_ipv4() -> Option<Vec<(Ipv4Addr, u8)>> {
    addresses(interfaces(false)?)
}

fn addresses(links: Vec<Link>) -> Option<Vec<(Ipv4Addr, u8)>> {
    Some(links.into_iter().map(|link| (link.ip, link.bits)).collect())
}

/// Texto UTF-16 terminado em zero, limitado para nunca ler sem fim.
#[cfg(windows)]
unsafe fn wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let length = (0..256).take_while(|&index| *text.add(index) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
}

#[cfg(windows)]
fn interfaces(lan: bool) -> Option<Vec<Link>> {
    use windows_sys::Win32::{
        Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, NO_ERROR},
        NetworkManagement::{
            IpHelper::{
                GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
                GAA_FLAG_SKIP_MULTICAST, IF_TYPE_PPP, IF_TYPE_PROP_VIRTUAL,
                IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
            },
            Ndis::IfOperStatusUp,
        },
        Networking::WinSock::{AF_INET, SOCKADDR_IN},
    };

    let mut size = 16_384;
    for _ in 0..3 {
        if size > 1_048_576 {
            return None;
        }
        // The API writes both aligned adapter structures and their linked lists into this buffer.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let mut adapter = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET),
                GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_SKIP_MULTICAST,
                std::ptr::null(),
                adapter,
                &mut size,
            )
        };
        match result {
            ERROR_BUFFER_OVERFLOW => continue,
            ERROR_NO_DATA => return Some(vec![]),
            NO_ERROR => {}
            _ => return None,
        }
        let mut interfaces = Vec::new();
        // All pointers are furnished by the successful OS call and remain valid while buffer lives.
        unsafe {
            while let Some(current) = adapter.as_ref() {
                adapter = current.Next;
                if current.OperStatus != IfOperStatusUp
                    || (lan
                        && (matches!(
                            current.IfType,
                            IF_TYPE_PPP
                                | IF_TYPE_SOFTWARE_LOOPBACK
                                | IF_TYPE_TUNNEL
                                | IF_TYPE_PROP_VIRTUAL
                        )
                            // Uma placa de rede local sempre tem endereço físico.
                            || current.PhysicalAddressLength == 0
                            || tunnel_name(&wide(current.Description))
                            || tunnel_name(&wide(current.FriendlyName))))
                {
                    continue;
                }
                let mut unicast = current.FirstUnicastAddress;
                while let Some(address) = unicast.as_ref() {
                    unicast = address.Next;
                    if address.Address.iSockaddrLength < std::mem::size_of::<SOCKADDR_IN>() as i32 {
                        continue;
                    }
                    if let Some(socket) = address.Address.lpSockaddr.cast::<SOCKADDR_IN>().as_ref()
                    {
                        if socket.sin_family == AF_INET {
                            interfaces.push(Link {
                                ip: Ipv4Addr::from(socket.sin_addr.S_un.S_addr.to_ne_bytes()),
                                bits: address.OnLinkPrefixLength,
                                id: if current.AdapterName.is_null() {
                                    String::new()
                                } else {
                                    std::ffi::CStr::from_ptr(current.AdapterName.cast())
                                        .to_string_lossy()
                                        .into_owned()
                                },
                                label: wide(current.FriendlyName),
                            });
                        }
                    }
                }
            }
        }
        return Some(interfaces);
    }
    None
}

/// Só o BSD guarda o tamanho dentro do endereço. No Linux, a família já o determina.
#[cfg(unix)]
fn length(_address: &libc::sockaddr) -> usize {
    #[cfg(target_os = "macos")]
    return _address.sa_len.into();
    #[cfg(not(target_os = "macos"))]
    std::mem::size_of::<libc::sockaddr_in>()
}

#[cfg(unix)]
fn interfaces(lan: bool) -> Option<Vec<Link>> {
    let mut list = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return None;
    }
    let mut links = Vec::new();
    // getifaddrs owns the socket addresses and netmasks until freeifaddrs.
    unsafe {
        let mut next = list;
        while let Some(link) = next.as_ref() {
            next = link.ifa_next;
            let flags = link.ifa_flags as libc::c_int;
            if flags & libc::IFF_UP == 0
                || (lan
                    && (flags & libc::IFF_BROADCAST == 0
                        || flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) != 0
                        || link.ifa_name.is_null()
                        || tunnel_name(&std::ffi::CStr::from_ptr(link.ifa_name).to_string_lossy())))
            {
                continue;
            }
            let (Some(address), Some(netmask)) =
                (link.ifa_addr.as_ref(), link.ifa_netmask.as_ref())
            else {
                continue;
            };
            if address.sa_family as libc::c_int != libc::AF_INET
                || length(address) < std::mem::size_of::<libc::sockaddr_in>()
            {
                continue;
            }
            let address = &*link.ifa_addr.cast::<libc::sockaddr_in>();
            // BSD can shorten the sockaddr of a netmask by omitting trailing zero octets.
            let offset = std::mem::offset_of!(libc::sockaddr_in, sin_addr);
            let end = length(netmask).min(offset + 4);
            if end <= offset {
                continue;
            }
            let bytes =
                std::slice::from_raw_parts(link.ifa_netmask.cast::<u8>().add(offset), end - offset);
            let prefix = bytes.iter().map(|octet| octet.count_ones() as u8).sum();
            let name = if link.ifa_name.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(link.ifa_name)
                    .to_string_lossy()
                    .into_owned()
            };
            links.push(Link {
                ip: Ipv4Addr::from(address.sin_addr.s_addr.to_ne_bytes()),
                bits: prefix,
                id: name.clone(),
                label: name,
            });
        }
        if !list.is_null() {
            libc::freeifaddrs(list);
        }
    }
    Some(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vpn_adapters_are_not_local_networks() {
        for name in [
            "WireGuard Tunnel",
            "Tailscale Tunnel",
            "TAP-Windows Adapter V9",
            "ZeroTier Virtual Port",
            "Fortinet SSL VPN Virtual Ethernet Adapter",
            "utun4",
            "feth1234",
            "ppp0",
        ] {
            assert!(tunnel_name(name), "{name}");
        }
        for name in [
            "Intel(R) Ethernet Connection I219-V",
            "Realtek PCIe GbE Family Controller",
            "Wi-Fi",
            "Hyper-V Virtual Ethernet Adapter",
            "en0",
            "bridge100",
            "tunnelbear-less",
            "",
        ] {
            assert!(!tunnel_name(name), "{name}");
        }
    }

    #[test]
    fn a_destination_must_share_a_local_subnet() {
        let links = [(Ipv4Addr::new(192, 168, 1, 10), 24)];
        assert!(contains(&links, Ipv4Addr::new(192, 168, 1, 77)));
        assert!(!contains(&links, Ipv4Addr::new(192, 168, 2, 77)));
        assert!(!contains(&links, Ipv4Addr::new(100, 91, 20, 10)));
        assert!(!contains(&[], Ipv4Addr::new(192, 168, 1, 77)));
    }
}
