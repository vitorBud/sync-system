use std::{collections::HashSet, io, net::Ipv4Addr};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::integrations::{
    network,
    power::{self, BridgePath},
};

use super::{protocol, store};

const REQUEST_WINDOW_MS: u64 = 90_000;
const RATE_WINDOW_MS: i64 = 60_000;
const RETAIN_MS: i64 = 86_400_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Target {
    pub(crate) fingerprint: String,
    pub(crate) mac: String,
    pub(crate) broadcast: String,
    pub(crate) requesters: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    enabled: bool,
    keep_awake: bool,
    /// Placa preferida quando mais de uma alcança a rede do destino.
    link: Option<String>,
    links: Vec<LinkChoice>,
    targets: Vec<Target>,
    history: Vec<History>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkChoice {
    id: String,
    label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct History {
    id: String,
    requester: String,
    target: String,
    at_utc_ms: i64,
    result: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Availability {
    Ready,
    Denied,
    NoLocalLink,
    AmbiguousLink,
}

impl Availability {
    /// A 0.2.3 não conhece os motivos novos e recusaria a resposta inteira.
    pub(super) fn for_legacy(self) -> Self {
        match self {
            Self::AmbiguousLink => Self::NoLocalLink,
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Outcome {
    Sent,
    Denied,
    NoLocalLink,
    Duplicate,
    RateLimited,
    Failed,
    Unconfirmed,
    AmbiguousLink,
    /// Os relógios dos dois computadores diferem mais que a janela do pedido.
    ClockSkew,
}

impl Outcome {
    pub(super) fn for_legacy(self) -> Self {
        match self {
            Self::AmbiguousLink => Self::NoLocalLink,
            Self::ClockSkew => Self::Denied,
            other => other,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    pub(crate) received: bool,
    pub(crate) outcome: Outcome,
}

pub(super) fn status(db: &Connection) -> rusqlite::Result<Status> {
    let (enabled, keep_awake, link) = db.query_row(
        "SELECT enabled,keep_awake,link FROM connect_bridge WHERE singleton=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let mut links: Vec<LinkChoice> = Vec::new();
    for link in network::lan_links().unwrap_or_default() {
        if link.ip.is_private() && !links.iter().any(|known| known.id == link.id) {
            links.push(LinkChoice {
                id: link.id,
                label: link.label,
            });
        }
    }
    let mut targets = db.prepare_cached(
        "SELECT target,mac,broadcast FROM connect_bridge_targets ORDER BY target LIMIT 32",
    )?;
    let targets = targets.query_map([], |row| {
        let fingerprint: String = row.get(0)?;
        let mut grants = db.prepare_cached("SELECT requester FROM connect_bridge_grants WHERE target=?1 ORDER BY requester LIMIT 32")?;
        let requesters = grants.query_map([&fingerprint], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(Target { fingerprint, mac: row.get(1)?, broadcast: row.get(2)?, requesters })
    })?.collect::<rusqlite::Result<_>>()?;
    let mut history = db.prepare_cached("SELECT id,requester,target,at_utc_ms,result FROM connect_bridge_history ORDER BY at_utc_ms DESC,id LIMIT 20")?;
    let history = history
        .query_map([], |row| {
            Ok(History {
                id: row.get(0)?,
                requester: row.get(1)?,
                target: row.get(2)?,
                at_utc_ms: row.get(3)?,
                result: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Status {
        enabled,
        keep_awake,
        link,
        links,
        targets,
        history,
    })
}

pub(super) fn set_enabled(db: &Connection, enabled: bool) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE connect_bridge SET enabled=?1 WHERE singleton=1",
        [enabled],
    )?;
    Ok(())
}

/// Se o Bridge está ligado e deve manter este computador acordado.
pub(super) fn wants_awake(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT enabled=1 AND keep_awake=1 FROM connect_bridge WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

pub(super) fn set_options(db: &Connection, keep_awake: bool, link: Option<&str>) -> io::Result<()> {
    if link.is_some_and(|id| id.is_empty() || id.len() > 128 || id.chars().any(char::is_control)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    db.execute(
        "UPDATE connect_bridge SET keep_awake=?1,link=?2 WHERE singleton=1",
        params![keep_awake, link],
    )
    .map(|_| ())
    .map_err(io::Error::other)
}

fn preferred_link(db: &Connection) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT link FROM connect_bridge WHERE singleton=1",
        [],
        |row| row.get(0),
    )
}

pub(super) fn save(db: &mut Connection, target: Target) -> io::Result<()> {
    let mac = target.mac.trim();
    let broadcast = target.broadcast.trim();
    if !protocol::valid_fingerprint(&target.fingerprint)
        || target.requesters.len() > 31
        || target
            .requesters
            .iter()
            .any(|key| key == &target.fingerprint || !protocol::valid_fingerprint(key))
        || power::bridge_destination(mac, broadcast).is_err()
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let tx = db.transaction().map_err(io::Error::other)?;
    for peer in std::iter::once(&target.fingerprint).chain(&target.requesters) {
        if store::find(&tx, peer).map_err(io::Error::other)?.is_none() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    tx.execute(
        "INSERT INTO connect_bridge_targets(target,mac,broadcast) VALUES(?1,?2,?3)
        ON CONFLICT(target) DO UPDATE SET mac=excluded.mac,broadcast=excluded.broadcast",
        params![target.fingerprint, mac, broadcast],
    )
    .map_err(io::Error::other)?;
    tx.execute(
        "DELETE FROM connect_bridge_grants WHERE target=?1",
        [&target.fingerprint],
    )
    .map_err(io::Error::other)?;
    for requester in target.requesters.iter().collect::<HashSet<_>>() {
        tx.execute(
            "INSERT INTO connect_bridge_grants(target,requester) VALUES(?1,?2)",
            params![target.fingerprint, requester],
        )
        .map_err(io::Error::other)?;
    }
    tx.commit().map_err(io::Error::other)
}

pub(super) fn remove(db: &Connection, target: &str) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM connect_bridge_targets WHERE target=?1",
        [target],
    )?;
    Ok(())
}

fn permitted(
    db: &Connection,
    requester: &str,
    installation: &str,
) -> rusqlite::Result<Option<(String, String, String)>> {
    db.query_row("SELECT t.target,t.mac,t.broadcast FROM connect_bridge_targets t
        JOIN connect_bridge_grants g ON g.target=t.target
        JOIN connect_peers p ON p.fingerprint=t.target
        WHERE g.requester=?1 AND p.installation=?2 AND (SELECT enabled FROM connect_bridge WHERE singleton=1)=1",
        params![requester, installation], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional()
}

pub(super) fn availability(
    db: &Connection,
    requester: &str,
    installation: &str,
) -> rusqlite::Result<Availability> {
    let Some((_, mac, broadcast)) = permitted(db, requester, installation)? else {
        return Ok(Availability::Denied);
    };
    let link = preferred_link(db)?;
    Ok(
        match power::bridge_destination(&mac, &broadcast)
            .map(|target| power::bridge_path(target, link.as_deref()))
        {
            Ok(BridgePath::Source(_)) => Availability::Ready,
            Ok(BridgePath::Ambiguous) => Availability::AmbiguousLink,
            Ok(BridgePath::Missing) | Err(_) => Availability::NoLocalLink,
        },
    )
}

pub(super) fn fresh(issued: i64, now: i64) -> bool {
    issued > 0 && issued.abs_diff(now) <= REQUEST_WINDOW_MS
}

pub(super) fn wake(
    db: &mut Connection,
    requester: &str,
    installation: &str,
    id: &str,
    issued: i64,
    now: i64,
    find_source: impl FnOnce(Ipv4Addr, Option<&str>) -> BridgePath,
    send: impl FnOnce(&str, Ipv4Addr, Ipv4Addr) -> Result<(), String>,
) -> rusqlite::Result<Outcome> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some((target, mac, broadcast)) = permitted(&tx, requester, installation)? else {
        return Ok(Outcome::Denied);
    };
    // Só quem tem permissão fica sabendo que o motivo é o relógio.
    if !fresh(issued, now) {
        return Ok(Outcome::ClockSkew);
    }
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM connect_bridge_history WHERE id=?1)",
        [id],
        |row| row.get::<_, bool>(0),
    )? {
        return Ok(Outcome::Duplicate);
    }
    let (total, from_peer): (i64, i64) = tx.query_row(
        "SELECT count(*),count(CASE WHEN requester=?1 THEN 1 END) FROM connect_bridge_history WHERE at_utc_ms>=?2",
        params![requester, now.saturating_sub(RATE_WINDOW_MS)], |row| Ok((row.get(0)?,row.get(1)?)))?;
    if total >= 8 || from_peer >= 2 {
        return Ok(Outcome::RateLimited);
    }
    tx.execute(
        "DELETE FROM connect_bridge_history WHERE at_utc_ms<?1 OR id IN (
        SELECT id FROM connect_bridge_history ORDER BY at_utc_ms DESC,id LIMIT -1 OFFSET 127)",
        [now.saturating_sub(RETAIN_MS)],
    )?;
    tx.execute(
        "INSERT INTO connect_bridge_history VALUES(?1,?2,?3,?4,'received')",
        params![id, requester, target, now],
    )?;
    tx.commit()?;
    // The service holds its policy lock through the local send. Reserving the
    // request first prevents an uncertain result from becoming a second send.
    let link = preferred_link(db)?;
    let outcome = match power::bridge_destination(&mac, &broadcast) {
        Err(_) => Outcome::NoLocalLink,
        Ok(destination) => match find_source(destination, link.as_deref()) {
            BridgePath::Source(source) if send(&mac, destination, source).is_ok() => Outcome::Sent,
            BridgePath::Source(_) => Outcome::Failed,
            BridgePath::Ambiguous => Outcome::AmbiguousLink,
            BridgePath::Missing => Outcome::NoLocalLink,
        },
    };
    let result = if outcome == Outcome::Sent {
        "sent"
    } else {
        "failed"
    };
    db.execute(
        "UPDATE connect_bridge_history SET result=?2 WHERE id=?1",
        params![id, result],
    )?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use uuid::Uuid;

    fn paired(db: &mut Connection, key: char) -> store::Peer {
        let peer = store::Peer {
            fingerprint: key.to_string().repeat(64),
            installation: Uuid::new_v4().to_string(),
            name: "Dispositivo".into(),
            address: "192.168.10.2:45000".into(),
            last_seen: None,
            private_endpoint: None,
            previous: None,
            internet: Default::default(),
        };
        store::remember(db, &peer).unwrap();
        peer
    }

    #[test]
    fn wake_requires_consent_deduplicates_and_limits_requests_across_restarts() {
        let fixture = tempfile::tempdir().unwrap();
        let mut db = store::open(fixture.path()).unwrap();
        let requester = paired(&mut db, 'a');
        let destination = paired(&mut db, 'b');
        let other = paired(&mut db, 'c');
        let config = Target {
            fingerprint: destination.fingerprint.clone(),
            mac: "02:11:22:33:44:55".into(),
            broadcast: "192.168.10.255".into(),
            requesters: vec![requester.fingerprint.clone()],
        };
        save(&mut db, config).unwrap();
        let sends = Cell::new(0);
        let now = 170_000_000;
        let id = Uuid::new_v4().to_string();
        let send = |db: &mut Connection, key: &str, id: &str, issued: i64, link: bool| {
            wake(
                db,
                key,
                &destination.installation,
                id,
                issued,
                now,
                |_, _| {
                    if link {
                        BridgePath::Source(Ipv4Addr::new(192, 168, 10, 5))
                    } else {
                        BridgePath::Ambiguous
                    }
                },
                |mac, target, source| {
                    assert_eq!(mac, "02:11:22:33:44:55");
                    assert_eq!(target, Ipv4Addr::new(192, 168, 10, 255));
                    assert_eq!(source, Ipv4Addr::new(192, 168, 10, 5));
                    sends.set(sends.get() + 1);
                    Ok(())
                },
            )
            .unwrap()
        };
        assert_eq!(
            send(&mut db, &requester.fingerprint, &id, now, true),
            Outcome::Denied
        );
        set_enabled(&db, true).unwrap();
        assert_eq!(
            send(&mut db, &other.fingerprint, &id, now, true),
            Outcome::Denied
        );
        assert_eq!(
            send(&mut db, &"d".repeat(64), &id, now, true),
            Outcome::Denied
        );
        assert_eq!(
            send(&mut db, &requester.fingerprint, &id, now - 100_000, true),
            Outcome::ClockSkew
        );
        // Sem permissão, o motivo não revela nada sobre o Bridge.
        assert_eq!(
            send(&mut db, &other.fingerprint, &id, now - 100_000, true),
            Outcome::Denied
        );
        assert_eq!(sends.get(), 0);
        assert_eq!(
            send(&mut db, &requester.fingerprint, &id, now, true),
            Outcome::Sent
        );
        drop(db);
        let mut db = store::open(fixture.path()).unwrap();
        assert_eq!(
            send(&mut db, &requester.fingerprint, &id, now, true),
            Outcome::Duplicate
        );
        assert_eq!(
            send(
                &mut db,
                &requester.fingerprint,
                &Uuid::new_v4().to_string(),
                now,
                false
            ),
            Outcome::AmbiguousLink
        );
        assert_eq!(Outcome::AmbiguousLink.for_legacy(), Outcome::NoLocalLink);
        assert_eq!(Outcome::ClockSkew.for_legacy(), Outcome::Denied);
        assert_eq!(
            send(
                &mut db,
                &requester.fingerprint,
                &Uuid::new_v4().to_string(),
                now,
                true
            ),
            Outcome::RateLimited
        );
        store::revoke(&db, &requester.fingerprint).unwrap();
        assert_eq!(
            send(
                &mut db,
                &requester.fingerprint,
                &Uuid::new_v4().to_string(),
                now,
                true
            ),
            Outcome::Denied
        );
        assert_eq!(sends.get(), 1);
        assert_eq!(status(&db).unwrap().history.len(), 2);
    }
}
