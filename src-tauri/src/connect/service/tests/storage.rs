//! Totais de armazenamento entre dois computadores pareados.

use super::*;
use crate::storage::report::Report;

fn sample() -> Report {
    serde_json::from_value(serde_json::json!({
        "analyzedAtUtcMs": 1_000,
        "disks": [{ "system": true, "total": 500, "free": 200 }],
        "sizes": { "videos": 120 },
        "groups": { "candidate": { "items": 2, "used": 40, "frees": 30 } }
    }))
    .unwrap()
}

#[test]
fn totals_need_permission_and_revoking_takes_effect_at_once() {
    let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let a = isolated_peer(folders[0].path(), "PC");
    let b = isolated_peer(folders[1].path(), "Mac");
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = asked.clone();
    b.report_storage_with(Arc::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
        Some(sample())
    }));
    a.report_storage_with(Arc::new(|| None));
    wait_for(|| {
        probe_soon(&a, &b_key);
        probe_soon(&b, &a_key);
        let ready = |connect: &Connect| {
            let peer = connect.storage_peers().unwrap().remove(0);
            assert!(!peer.allowed);
            peer.responding && peer.supported == Some(true)
        };
        (ready(&a) && ready(&b)).then_some(())
    });

    // Começa desligado, e o pedido nem chega a montar o relatório.
    assert_eq!(a.storage_of(&b_key).unwrap(), None);
    assert_eq!(asked.load(Ordering::Relaxed), 0);
    b.allow_storage(&a_key, true).unwrap();
    assert_eq!(a.storage_of(&b_key).unwrap(), Some(sample()));
    // A permissão vale num sentido só, e uma falha não parece uma recusa.
    assert_eq!(b.storage_of(&a_key).unwrap(), None);
    a.allow_storage(&b_key, true).unwrap();
    assert!(b.storage_of(&a_key).is_err());

    b.allow_storage(&a_key, false).unwrap();
    assert_eq!(a.storage_of(&b_key).unwrap(), None);
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    assert!(b.allow_storage(&"c".repeat(64), true).is_err());
}

#[test]
fn a_report_with_unknown_fields_or_impossible_numbers_is_refused() {
    let mut value = serde_json::to_value(sample()).unwrap();
    value["path"] = "x".into();
    assert!(serde_json::from_value::<Report>(value).is_err());
    let mut report = sample();
    report.disks[0].free = 501;
    assert!(!report.plausible(2_000));
}
