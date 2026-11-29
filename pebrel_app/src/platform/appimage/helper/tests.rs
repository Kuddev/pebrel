use super::*;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::symlink;
use std::process::Command;

#[test]
fn remounts_keep_one_executable_and_distinct_helpers_remain_runnable() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("user's data");
    let mount = root.path().join("mount-a");
    fs::create_dir(&mount).unwrap();
    let packaged = mount.join("pebrel-hook");
    let first = b"#!/bin/sh\nprintf first";
    fs::write(&packaged, first).unwrap();
    let (saved, id) = install(Some(&data), None, &packaged).unwrap();
    fs::remove_dir_all(&mount).unwrap();
    assert_eq!(Command::new(&saved).output().unwrap().stdout, b"first");
    assert_eq!(saved.metadata().unwrap().mode() & 0o777, 0o700);

    let second_mount = root.path().join("other-mount");
    fs::create_dir(&second_mount).unwrap();
    let packaged = second_mount.join("pebrel-hook");
    fs::write(&packaged, first).unwrap();
    assert_eq!(install(Some(&data), None, &packaged).unwrap(), (saved.clone(), id));

    fs::write(&packaged, b"#!/bin/sh\nprintf second").unwrap();
    let (next, _) = install(Some(&data), None, &packaged).unwrap();
    assert_ne!(next, saved);
    assert_eq!(Command::new(next).output().unwrap().stdout, b"second");
    assert_eq!(Command::new(saved).output().unwrap().stdout, b"first");
}

#[test]
fn simultaneous_installers_publish_the_same_complete_file() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("packaged");
    let data = root.path().join("data");
    fs::write(&source, b"packaged helper").unwrap();
    let start = std::sync::Barrier::new(6);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..6)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    install(Some(&data), None, &source).unwrap().0
                })
            })
            .collect();
        let paths: Vec<_> = workers.into_iter().map(|worker| worker.join().unwrap()).collect();
        assert!(paths.iter().all(|path| *path == paths[0]));
        assert_eq!(fs::read(&paths[0]).unwrap(), b"packaged helper");
        assert_eq!(fs::read_dir(paths[0].parent().unwrap()).unwrap().count(), 1);
    });
}

#[test]
fn edited_or_redirected_targets_are_preserved() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("packaged");
    let data = root.path().join("data");
    fs::write(&source, b"product").unwrap();
    let (saved, _) = install(Some(&data), None, &source).unwrap();
    fs::write(&saved, b"changed").unwrap();
    assert!(install(Some(&data), None, &source).is_err());
    assert_eq!(fs::read(&saved).unwrap(), b"changed");
    fs::remove_file(&saved).unwrap();
    symlink(&source, &saved).unwrap();
    assert!(install(Some(&data), None, &source).is_err());
    assert_eq!(fs::read(&source).unwrap(), b"product");
}

#[test]
fn provider_commands_use_a_utf8_directory_or_report_the_unrepresentable_path() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("packaged");
    fs::write(&source, b"#!/bin/sh\nprintf ready").unwrap();
    let home = root.path().join("user home");
    let data = root.path().join(OsStr::from_bytes(b"data-\xff"));
    fs::create_dir(&data).unwrap();
    let alias = root.path().join("data-link");
    symlink(&data, &alias).unwrap();
    for xdg in [&data, &alias] {
        let (saved, _) = install(Some(xdg), Some(&home), &source).unwrap();
        assert!(saved.starts_with(home.join(".local/share")));
        let command = saved.to_str().unwrap();
        assert_eq!(Command::new(command).output().unwrap().stdout, b"ready");
    }
    assert!(fs::read_dir(&data).unwrap().next().is_none());
    let error = install(Some(&alias), Some(&data), &source).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("UTF-8"));
}
