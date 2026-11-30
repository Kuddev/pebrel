#[cfg(unix)]
#[test]
fn qa_slow_git_is_not_on_the_directory_toggle_thread() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("project");
    let sub = root.join("generated");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("output.txt"), b"fixture").unwrap();
    let init = std::process::Command::new("git").args(["init", "-q"]).arg(&root).status().unwrap();
    assert!(init.success());
    std::fs::write(root.join(".gitignore"), b"generated/\n").unwrap();
    let bin = fixture.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let script = bin.join("git");
    std::fs::write(&script, "#!/bin/sh\nprintf 'check-ignore\\n' >> \"$PEBREL_SIDE_PANEL_GIT_CALLS\"\n/bin/sleep 0.30\nexec /usr/bin/git \"$@\"\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let calls = fixture.path().join("calls");
    let mut panel = SidePanel::new();
    panel.open = true;
    panel.root = Some(root.clone());
    panel.tree_rows = SidePanel::tree_rows(&root, &panel.expanded);
    panel.rows.clone_from(&panel.tree_rows);
    let index = panel.rows.iter().position(|row| row.path == sub).unwrap();
    let old_path = std::env::var_os("PATH").unwrap();
    let mut paths = vec![bin];
    paths.extend(std::env::split_paths(&old_path));
    // This witness runs alone in a dedicated process after the normal suite.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
        std::env::set_var("PEBREL_SIDE_PANEL_GIT_CALLS", &calls);
    }
    let count = || std::fs::read_to_string(&calls).unwrap_or_default().lines().count();
    let started = Instant::now();
    assert!(panel.click_row(index));
    let expand_ms = started.elapsed().as_millis();
    let after_expand = count();
    assert!(panel.file_rows().iter().any(|row| row.path == sub.join("output.txt")));
    let started = Instant::now();
    assert!(panel.click_row(index));
    let collapse_ms = started.elapsed().as_millis();
    let after_collapse = count();
    unsafe {
        std::env::set_var("PATH", old_path);
    }
    println!(
        "SIDE_PANEL_TOGGLE expand_ms={expand_ms} collapse_ms={collapse_ms} git_expand={after_expand} git_total={after_collapse}"
    );
    let expected_sync = std::env::var("PEBREL_SIDE_PANEL_EXPECT_SYNC").as_deref() == Ok("1");
    assert_eq!(after_expand, usize::from(expected_sync));
    assert_eq!(after_collapse, if expected_sync { 2 } else { 0 });
    if expected_sync {
        assert!(expand_ms >= 250 && collapse_ms >= 250);
    }
    // An absent directory remains a failed expansion, not a silently open row.
    std::fs::remove_dir_all(&sub).unwrap();
    let result = panel.click_row(index);
    if !expected_sync {
        assert!(!result);
        assert!(panel.needs_refresh);
    }
    panel.file_index.release_for_test();
}
