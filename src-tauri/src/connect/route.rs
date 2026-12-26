use std::{
    io,
    net::{Ipv4Addr, SocketAddrV4},
};

use serde::Serialize;

use super::{internet::Id, protocol};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Kind {
    Local,
    Private,
    /// Direta ou pelo servidor de passagem. O transporte escolhe e pode trocar durante o uso.
    Internet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Candidate {
    Local(SocketAddrV4),
    Private(SocketAddrV4),
    Internet(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Local,
    PrivateOutbound(SocketAddrV4),
    PrivateInbound(SocketAddrV4),
    /// O identificador precisa ser o que este par informou, além da chave do pareamento.
    Internet(Id),
    /// Repassada pelo SYNC da pessoa ao serviço do sistema, neste computador. A rota já foi
    /// conferida por quem repassou, e a chave do par é conferida de novo aqui.
    Inside,
}

impl Scope {
    pub(super) fn kind(self) -> Kind {
        match self {
            Self::Local | Self::Inside => Kind::Local,
            Self::PrivateOutbound(_) | Self::PrivateInbound(_) => Kind::Private,
            Self::Internet(_) => Kind::Internet,
        }
    }
}

impl Candidate {
    pub(super) fn scope(self) -> Scope {
        match self {
            Self::Local(_) => Scope::Local,
            Self::Private(address) => Scope::PrivateOutbound(address),
            Self::Internet(id) => Scope::Internet(id),
        }
    }

    pub(super) fn kind(self) -> Kind {
        self.scope().kind()
    }

    /// Só a rede local ensina o endereço de um par.
    pub(super) fn lan(self) -> Option<Ipv4Addr> {
        match self {
            Self::Local(address) => Some(*address.ip()),
            _ => None,
        }
    }
}

pub(super) fn private_ip(ip: Ipv4Addr, loopback: bool) -> bool {
    let [a, b, _, _] = ip.octets();
    ip.is_private() || (a == 100 && (64..=127).contains(&b)) || (loopback && ip.is_loopback())
}

pub(super) fn private_endpoint(value: &str, loopback: bool) -> io::Result<SocketAddrV4> {
    value
        .trim()
        .parse::<SocketAddrV4>()
        .ok()
        .filter(|address| address.port() != 0 && private_ip(*address.ip(), loopback))
        .ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

pub(super) fn candidates(
    discovered: Option<SocketAddrV4>,
    stored: &str,
    private: Option<&str>,
    internet: Option<Id>,
    loopback: bool,
) -> Vec<Candidate> {
    let private = private.and_then(|value| private_endpoint(value, loopback).ok());
    let local =
        paired_address(discovered, stored, loopback).filter(|address| Some(*address) != private);
    local
        .map(Candidate::Local)
        .into_iter()
        .chain(private.map(Candidate::Private))
        .chain(internet.map(Candidate::Internet))
        .collect()
}

/// Locate a paired origin without changing its trust or authorizing the channel.
pub(super) fn paired_address(
    discovered: Option<SocketAddrV4>,
    stored: &str,
    loopback: bool,
) -> Option<SocketAddrV4> {
    let usable =
        |address: &SocketAddrV4| address.port() != 0 && protocol::local(*address.ip(), loopback);
    discovered
        .filter(usable)
        .or_else(|| stored.parse().ok().filter(usable))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_changes_update_routing_without_granting_public_access() {
        let old = "192.168.1.25:45000";
        let new = "10.0.0.20:45001".parse().unwrap();
        assert_eq!(paired_address(Some(new), old, false), Some(new));
        assert_eq!(paired_address(None, old, false), old.parse().ok());
        for invalid in [
            "8.8.8.8:45000",
            "127.0.0.1:45000",
            "192.168.0.24:0",
            "invalid",
        ] {
            assert_eq!(paired_address(None, invalid, false), None);
        }
    }

    #[test]
    fn arbitrary_commands_are_not_part_of_the_connect_protocol() {
        assert!(serde_json::from_value::<protocol::Operation>(
            serde_json::json!({"kind":"presence"})
        )
        .is_ok());
        for operation in ["wake", "execute"] {
            assert!(serde_json::from_value::<protocol::Operation>(
                serde_json::json!({"kind":operation})
            )
            .is_err());
        }
    }

    #[test]
    fn chosen_routes_follow_the_lan_in_order() {
        let private = "100.91.20.10:44763";
        let id = Id::of(&[7; 32]);
        let paths = candidates(None, "192.168.1.25:45123", Some(private), Some(id), false);
        assert_eq!(
            paths.iter().map(|path| path.kind()).collect::<Vec<_>>(),
            [Kind::Local, Kind::Private, Kind::Internet]
        );
        assert_eq!(candidates(None, private, None, None, false).len(), 0);
        assert_eq!(
            candidates(None, "10.0.0.5:7", Some("10.0.0.5:7"), None, false).len(),
            1
        );
        for endpoint in [
            "100.128.0.1:10",
            "100.63.0.1:10",
            "8.8.8.8:53",
            "example.net:443",
            "127.0.0.1:10",
            "10.0.0.1:0",
            "0.0.0.0:44763",
            "169.254.1.2:44763",
        ] {
            assert!(private_endpoint(endpoint, false).is_err(), "{endpoint}");
        }
    }
}
