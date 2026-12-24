//! Conversa com o SYNC Bridge de outro computador e regras do Bridge local.

use super::*;

impl Connect {
    pub(in crate::connect) fn bridge_status(&self) -> io::Result<bridge::Status> {
        bridge::status(&self.state()?.db).map_err(io::Error::other)
    }

    pub(in crate::connect) fn set_bridge_enabled(&self, enabled: bool) -> io::Result<()> {
        let state = self.state()?;
        bridge::set_enabled(&state.db, enabled).map_err(io::Error::other)?;
        self.refresh_awake(&state);
        Ok(())
    }

    pub(in crate::connect) fn set_bridge_options(
        &self,
        keep_awake: bool,
        link: Option<&str>,
    ) -> io::Result<()> {
        let state = self.state()?;
        bridge::set_options(&state.db, keep_awake, link)?;
        self.refresh_awake(&state);
        Ok(())
    }

    /// Mantém o computador acordado só enquanto o Connect e o Bridge estão ligados.
    pub(super) fn refresh_awake(&self, state: &State) {
        let wanted = state.running.is_some() && bridge::wants_awake(&state.db).unwrap_or(false);
        self.0.awake.set(wanted);
    }

    pub(in crate::connect) fn save_bridge_target(&self, target: bridge::Target) -> io::Result<()> {
        bridge::save(&mut self.state()?.db, target)
    }

    pub(in crate::connect) fn remove_bridge_target(&self, target: &str) -> io::Result<()> {
        if !protocol::valid_fingerprint(target) {
            return Err(denied());
        }
        bridge::remove(&self.state()?.db, target).map_err(io::Error::other)
    }

    pub(in crate::connect) fn check_bridge(
        &self,
        relay: &str,
        target: &str,
    ) -> io::Result<bridge::Availability> {
        match self.bridge_exchange(relay, target, false)?.1 {
            Reply::BridgeStatus { availability } => Ok(availability),
            _ => Err(denied()),
        }
    }

    pub(crate) fn request_bridge_wake(
        &self,
        relay: &str,
        target: &str,
    ) -> io::Result<bridge::Receipt> {
        match self.bridge_exchange(relay, target, true)? {
            (received, Reply::BridgeWake { outcome }) => Ok(bridge::Receipt { received, outcome }),
            _ => Err(denied()),
        }
    }

    pub(super) fn bridge_exchange(
        &self,
        relay: &str,
        target: &str,
        wake: bool,
    ) -> io::Result<(bool, Reply)> {
        if !protocol::valid_fingerprint(relay)
            || !protocol::valid_fingerprint(target)
            || relay == target
        {
            return Err(denied());
        }
        let (live, peer, path) = {
            let state = self.state()?;
            Self::require(&state, relay, Feature::Bridge)?;
            Self::transfer_target(&state, relay)?
        };
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, path)?;
        let _watch = live.watch(&channel)?;
        let installation = {
            let state = self.state()?;
            if !Self::current(&state, &live)
                || !Self::outbound_allowed(&state, &peer, channel.scope)?
            {
                return Err(denied());
            }
            store::find(&state.db, target)
                .map_err(io::Error::other)?
                .ok_or_else(denied)?
                .installation
        };
        let id = Uuid::new_v4().to_string();
        let operation = if wake {
            Operation::BridgeWake {
                target: installation,
                issued_at_utc_ms: now_ms(),
            }
        } else {
            Operation::BridgeStatus {
                target: installation,
            }
        };
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation,
            },
        ))?;
        let mut reply: Frame<Reply> = channel.receive(None)?;
        if !reply.matches(&id) {
            return Err(denied());
        }
        let received = wake && matches!(reply.body, Reply::BridgeReceived);
        if received {
            reply = match channel.receive::<Frame<Reply>>(None) {
                Ok(result)
                    if result.matches(&id) && matches!(result.body, Reply::BridgeWake { .. }) =>
                {
                    result
                }
                _ => Frame::new(
                    id,
                    Reply::BridgeWake {
                        outcome: bridge::Outcome::Unconfirmed,
                    },
                ),
            };
        }
        if wake && !received {
            return Err(denied());
        }
        Ok((received, reply.body))
    }
}
