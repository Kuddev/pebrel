//! Launch the actual workspace binary in a disposable .app, not the test binary.
#![cfg(target_os = "macos")]

#[test]
fn launchservices_opens_one_window_per_directory_cold_and_warm() {
    assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    let status = std::process::Command::new("python3")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/conformance/folder_launch_qa.py"))
        .arg(env!("CARGO_BIN_EXE_pebrel"))
        .status()
        .unwrap();
    assert!(status.success());
}
