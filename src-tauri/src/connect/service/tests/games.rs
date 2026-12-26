//! Lista de jogos entre dois computadores pareados.

use super::*;
use crate::games::wire::Library;

fn sample() -> Library {
    serde_json::from_value(serde_json::json!({
        "games": [{ "name": "Jogo", "source": "steam", "sizeBytes": 10, "steamApp": 1 }],
        "partial": false
    }))
    .unwrap()
}

#[test]
fn the_list_needs_permission_and_old_answers_do_not_confirm_presence() {
    let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let a = isolated_peer(folders[0].path(), "PC");
    let b = isolated_peer(folders[1].path(), "Mac");
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    b.list_games_with(Arc::new(|| Some(sample())));
    a.list_games_with(Arc::new(|| None));
    wait_for(|| {
        probe_soon(&a, &b_key);
        probe_soon(&b, &a_key);
        let ready = |connect: &Connect| {
            let peer = connect.games_peers().unwrap().remove(0);
            assert!(!peer.allowed);
            peer.responding && peer.supported == Some(true)
        };
        (ready(&a) && ready(&b)).then_some(())
    });

    assert_eq!(a.games_of(&b_key).unwrap(), None);
    b.allow_games(&a_key, true).unwrap();
    assert_eq!(a.games_of(&b_key).unwrap(), Some(sample()));
    // Num sentido só, e uma falha não parece uma recusa.
    assert_eq!(b.games_of(&a_key).unwrap(), None);
    a.allow_games(&b_key, true).unwrap();
    assert!(b.games_of(&a_key).is_err());
    b.allow_games(&a_key, false).unwrap();
    assert_eq!(a.games_of(&b_key).unwrap(), None);
    assert!(b.allow_games(&"c".repeat(64), true).is_err());

    // Só uma resposta posterior ao pedido confirma que o computador está ligado.
    let asked = Instant::now() + Duration::from_millis(1);
    assert!(!a.answered_since(&b_key, asked + Duration::from_secs(600)));
    wait_for(|| {
        a.look_for(&b_key);
        a.answered_since(&b_key, asked).then_some(())
    });
    close(&b);
    let closed = Instant::now();
    a.look_for(&b_key);
    thread::sleep(Duration::from_millis(300));
    assert!(!a.answered_since(&b_key, closed));
    // O Bridge de ninguém pode despertar um par desconhecido.
    assert!(a.wake_relays(&b_key).is_empty());
}
