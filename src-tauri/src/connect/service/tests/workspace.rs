//! Workspace por uma conexão de verdade: permissão conferida a cada pergunta, retomada de um
//! arquivo pela metade e revogação.

use super::*;
use crate::workspace::{self, wire::Answer, wire::Ask, Net, Workspace};
use std::fs;

struct Side {
    folder: tempfile::TempDir,
    root: PathBuf,
    connect: Connect,
    workspace: Workspace,
}

fn side(name: &str) -> Side {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().canonicalize().unwrap();
    let root = home.join("Projeto");
    fs::create_dir(&root).unwrap();
    let connect = isolated_peer(&home.join("connect"), name);
    let workspace = workspace::fixture(&home, Arc::new(connect.clone()));
    connect.serve_workspace_with(workspace.clone());
    Side {
        folder,
        root,
        connect,
        workspace,
    }
}

#[test]
fn files_travel_over_a_real_connection_and_revoking_ends_it() {
    let (a, b) = (side("PC"), side("Mac"));
    pair(&a.connect, &b.connect);
    let (a_key, b_key) = (key_of(&a.connect), key_of(&b.connect));
    wait_for(|| {
        probe_soon(&a.connect, &b_key);
        probe_soon(&b.connect, &a_key);
        let ready = |connect: &Connect| {
            let peer = connect.workspace_peers().unwrap().remove(0);
            peer.responding && peer.supported == Some(true)
        };
        (ready(&a.connect) && ready(&b.connect)).then_some(())
    });
    fs::write(a.root.join("nota.txt"), "olá").unwrap();
    let id = a.workspace.add(&a.root, None).unwrap();

    // Pareados, mas sem nada dividido.
    let mut line = b.connect.workspace_line(&a_key).unwrap();
    assert!(matches!(line.ask(&Ask::Offers).unwrap(), Answer::Denied));
    a.workspace.share(&id, &b_key, true, false).unwrap();
    // A mesma conversa passa a responder, porque a permissão é conferida a cada pergunta.
    let Answer::Offers { spaces } = line.ask(&Ask::Offers).unwrap() else {
        panic!("sem workspaces");
    };
    assert_eq!((spaces.len(), &*spaces[0].name), (1, "Projeto"));
    assert!(spaces[0].sends && !spaces[0].receives);
    drop(line);

    b.workspace.add(&b.root, Some((&id, "Projeto"))).unwrap();
    b.workspace.share(&id, &a_key, false, true).unwrap();
    let trade = || wait_for(|| b.workspace.exchange_for_test(&id, &a_key).ok());
    assert!(trade().contains("preview"));
    b.workspace.begin(&id, &a_key).unwrap();
    assert!(trade().contains("\"received\":1"));
    assert_eq!(fs::read(b.root.join("nota.txt")).unwrap(), "olá".as_bytes());

    // Um arquivo de vários blocos, com o começo já no disco daqui.
    let large: Vec<u8> = (0..11_000_000u32).map(|n| (n % 251) as u8).collect();
    fs::write(a.root.join("grande.bin"), &large).unwrap();
    let hash = {
        let digest = ring::digest::digest(&ring::digest::SHA256, &large);
        let bytes = digest.as_ref().iter();
        bytes.map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    a.workspace.read_for_test(&id);
    let place = b.folder.path().join("parcial");
    fs::write(&place, &large[..9_000_000]).unwrap();
    let open = || {
        let file = File::options().read(true).write(true).open(&place);
        file.unwrap()
    };
    let ask = |hash: &str| Ask::File {
        space: id.clone(),
        key: "grande.bin".into(),
        hash: hash.into(),
        blocks: Vec::new(),
    };
    let stop = AtomicBool::new(false);
    let mut line = b.connect.workspace_line(&a_key).unwrap();
    let size = large.len() as u64;
    assert!(line.fetch(ask(&hash), size, &mut open(), &stop).unwrap());
    assert_eq!(fs::read(&place).unwrap(), large);
    // Uma versão que não existe mais não é trocada por outra.
    assert!(!line
        .fetch(ask(&"0".repeat(64)), size, &mut open(), &stop)
        .unwrap());
    assert!(trade().contains("\"received\":1"));
    assert_eq!(fs::read(b.root.join("grande.bin")).unwrap(), large);

    // Uma direção só: o outro lado não consegue ler daqui.
    let mut back = a.connect.workspace_line(&b_key).unwrap();
    let list = Ask::List {
        space: id.clone(),
        after: None,
    };
    assert!(matches!(back.ask(&list).unwrap(), Answer::Denied));

    a.workspace.unshare(&id, &b_key).unwrap();
    assert!(matches!(line.ask(&list).unwrap(), Answer::Denied));
    assert!(!line.fetch(ask(&hash), size, &mut open(), &stop).unwrap());
    a.connect.revoke(&b_key).unwrap();
    wait_for(|| b.connect.workspace_line(&a_key).is_err().then_some(()));
    assert!(a.connect.peers().unwrap().is_empty());
    for side in [&a, &b] {
        side.workspace.close_for_test();
        close(&side.connect);
    }
}
