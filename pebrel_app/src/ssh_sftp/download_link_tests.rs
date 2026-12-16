//! Folder downloads follow sibling aliases and reject a link back to an ancestor.
use super::*;
#[path = "document/tests/peer.rs"]
mod peer;

fn context() -> TaskContext {
    TaskContext {
        state: Arc::new(Mutex::new(SftpSnapshot {
            destination: "fixture".into(),
            path: "/".into(),
            entries: Vec::new(),
            phase: SftpPhase::Working,
            error: None,
            progress: None,
        })),
        task_control: Arc::new(AtomicUsize::new(0)),
        generation: Arc::new(AtomicU64::new(1)),
        task_generation: 1,
        wake: Arc::new(|| {}),
        last_wake: Arc::new(Mutex::new(Instant::now())),
    }
}

#[test]
fn download_and_remote_copy_follow_sibling_directory_links_but_reject_ancestor_cycles() {
    crate::ssh_session::runtime().unwrap().block_on(async {
        let (store, source) = peer::connect(b"").await;
        let (target, destination) = peer::connect(b"").await;
        {
            let mut store = store.lock().unwrap();
            for path in ["/project", "/project/releases", "/project/other"] {
                store.files.insert(
                    path.into(),
                    peer::Node { permissions: 0o40755, ..peer::Node::new(&[]) },
                );
            }
            store.files.insert("/project/releases/build.txt".into(), peer::Node::new(b"artifact"));
            for (path, link) in [
                ("/project/current", "releases"),
                ("/project/stable", "current"),
                ("/project/other/version", "../releases"),
                ("/project/latest.txt", "releases/build.txt"),
            ] {
                store.aliases.insert(path.into(), link.into());
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let project = SftpEntry::test("project", SftpEntryKind::Directory);
        let options = SftpTransferOptions::default();
        download_remote_entries(
            &source,
            vec![project.clone()],
            dir.path().to_owned(),
            options,
            &context(),
        )
        .await
        .unwrap();
        copy_remote_entries(&source, &destination, vec![project.clone()], "/", options, &context())
            .await
            .unwrap();
        for name in [
            "releases/build.txt",
            "current/build.txt",
            "stable/build.txt",
            "other/version/build.txt",
            "latest.txt",
        ] {
            let path = format!("project/{name}");
            assert_eq!(std::fs::read(dir.path().join(&path)).unwrap(), b"artifact");
            assert_eq!(target.lock().unwrap().files[&format!("/{path}")].data, b"artifact");
        }

        store.lock().unwrap().aliases.insert("/project/releases/self".into(), "../current".into());
        let refused = tempfile::tempdir().unwrap();
        let error = download_remote_entries(
            &source,
            vec![project],
            refused.path().to_owned(),
            options,
            &context(),
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("目录循环"), "{error}");
        assert!(std::fs::read_dir(refused.path()).unwrap().next().is_none());
    });
}

#[test]
fn directory_download_supports_readlink_only_servers() {
    crate::ssh_session::runtime().unwrap().block_on(async {
        let (store, source) = peer::connect(b"").await;
        {
            let mut store = store.lock().unwrap();
            store.unsupported_realpath = true;
            store.files.insert(
                "/releases".into(),
                peer::Node { permissions: 0o40755, ..peer::Node::new(&[]) },
            );
            store.files.insert("/releases/tag".into(), peer::Node::new(b"v1"));
            store.aliases.insert("/current".into(), "releases".into());
        }
        let dir = tempfile::tempdir().unwrap();
        download_remote_entries(
            &source,
            vec![
                SftpEntry::test("releases", SftpEntryKind::Directory),
                SftpEntry::test("current", SftpEntryKind::Symlink),
            ],
            dir.path().to_owned(),
            SftpTransferOptions::default(),
            &context(),
        )
        .await
        .unwrap();
        for name in ["releases/tag", "current/tag"] {
            assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), b"v1");
        }
    });
}

#[test]
fn planned_file_link_reads_its_original_target() {
    crate::ssh_session::runtime().unwrap().block_on(async {
        let (store, source) = peer::connect(b"old").await;
        {
            let mut store = store.lock().unwrap();
            store.files.insert("/next".into(), peer::Node::new(b"new"));
            store.aliases.insert("/current".into(), "config".into());
        }
        let dir = tempfile::tempdir().unwrap();
        let context = context();
        let plan = build_download_plan(
            &source,
            vec![SftpEntry::test("current", SftpEntryKind::Symlink)],
            dir.path().to_owned(),
            &context,
        )
        .await
        .unwrap();
        store.lock().unwrap().aliases.insert("/current".into(), "next".into());
        execute_download_plan(&source, plan, false, &context).await.unwrap();
        assert_eq!(std::fs::read(dir.path().join("current")).unwrap(), b"old");
    });
}
