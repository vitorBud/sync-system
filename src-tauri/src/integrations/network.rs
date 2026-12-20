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

pub(crate) fn ipv4_interfaces() -> Option<Vec<(Ipv4Addr, u8)>> {
    interfaces(true)
}

pub(crate) fn active_ipv4() -> Option<Vec<(Ipv4Addr, u8)>> {
    interfaces(false)
}

#[cfg(windows)]
fn interfaces(lan: bool) -> Option<Vec<(Ipv4Addr, u8)>> {
    use windows_sys::Win32::{
        Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, NO_ERROR},
        NetworkManagement::{
            IpHelper::{
                GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
                GAA_FLAG_SKIP_MULTICAST, IF_TYPE_PPP, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
                IP_ADAPTER_ADDRESSES_LH,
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
                        && matches!(
                            current.IfType,
                            IF_TYPE_PPP | IF_TYPE_SOFTWARE_LOOPBACK | IF_TYPE_TUNNEL
                        ))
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
                            interfaces.push((
                                Ipv4Addr::from(socket.sin_addr.S_un.S_addr.to_ne_bytes()),
                                address.OnLinkPrefixLength,
                            ));
                        }
                    }
                }
            }
        }
        return Some(interfaces);
    }
    None
}

#[cfg(target_os = "macos")]
fn interfaces(lan: bool) -> Option<Vec<(Ipv4Addr, u8)>> {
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
                        || flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) != 0))
            {
                continue;
            }
            let (Some(address), Some(netmask)) =
                (link.ifa_addr.as_ref(), link.ifa_netmask.as_ref())
            else {
                continue;
            };
            if address.sa_family as libc::c_int != libc::AF_INET
                || (address.sa_len as usize) < std::mem::size_of::<libc::sockaddr_in>()
            {
                continue;
            }
            let address = &*link.ifa_addr.cast::<libc::sockaddr_in>();
            // BSD can shorten the sockaddr of a netmask by omitting trailing zero octets.
            let offset = std::mem::offset_of!(libc::sockaddr_in, sin_addr);
            let end = (netmask.sa_len as usize).min(offset + 4);
            if end <= offset {
                continue;
            }
            let bytes =
                std::slice::from_raw_parts(link.ifa_netmask.cast::<u8>().add(offset), end - offset);
            let prefix = bytes.iter().map(|octet| octet.count_ones() as u8).sum();
            links.push((
                Ipv4Addr::from(address.sin_addr.s_addr.to_ne_bytes()),
                prefix,
            ));
        }
        if !list.is_null() {
            libc::freeifaddrs(list);
        }
    }
    Some(links)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn interfaces(_: bool) -> Option<Vec<(Ipv4Addr, u8)>> {
    None
}
