use std::net::SocketAddrV4;

use super::protocol;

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
    fn wake_and_arbitrary_commands_are_not_part_of_the_connect_protocol() {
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
}
