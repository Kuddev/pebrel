//! Drive the shipped CLI against an isolated loopback peer, never the user's resident.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const SECRET: &str = "synthetic-runtime-token-启动";
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

fn cli(config: &std::path::Path, endpoint: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pebrel"));
    command
        .args(["ctl", "request"])
        .env("PEBREL_CONFIG_DIR", config)
        .env("NEBULA_CONFIG_DIR", config)
        .env("PEBREL_RUNTIME_ENDPOINT", endpoint)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn check_output(output: &Output) -> Value {
    for bytes in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(SECRET) && !text.contains(TOKEN));
    }
    serde_json::from_slice(&output.stdout).expect("one JSON response")
}

#[test]
fn ctl_request_forwards_stdin_or_file_without_exposing_body_in_arguments_or_output() {
    let root = tempfile::tempdir().unwrap();
    let body = json!({"method":"tab.new", "params":{
        "window_target":"focused_existing", "argv":["provider", "two words", ""],
        "env":{"PROVIDER_TOKEN":SECRET}
    }});
    let bytes = serde_json::to_vec_pretty(&body).unwrap();
    for stdin in [true, false] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let endpoint = format!("{} {TOKEN}", listener.local_addr().unwrap().port());
        let mut command = cli(root.path(), &endpoint);
        if stdin {
            command.arg("--stdin");
        } else {
            let path = root.path().join("request body.json");
            std::fs::write(&path, &bytes).unwrap();
            command.arg("--file").arg(path);
        }
        assert!(command.get_args().all(|arg| !arg.to_string_lossy().contains(SECRET)));
        let mut child = command.spawn().unwrap();
        if stdin {
            child.stdin.take().unwrap().write_all(&bytes).unwrap();
        }
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(child.try_wait().unwrap().is_none(), "CLI exited before sending");
                    assert!(Instant::now() < deadline, "CLI failed to connect");
                    std::thread::sleep(Duration::from_millis(10));
                },
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let frame: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(frame["protocol"], "nebula.runtime");
        assert_eq!(frame["version"], 1);
        assert!(frame["token"] == TOKEN && frame["params"] == body["params"]);
        assert_eq!(frame["method"], "tab.new");
        let response = json!({"protocol":"nebula.runtime","version":1,"id":frame["id"],
            "ok":true,"result":{"action":{"window_id":12,"pane_id":48},"snapshot":{}}});
        writeln!(stream, "{response}").unwrap();
        drop(stream);
        let output = child.wait_with_output().unwrap();
        assert_eq!(check_output(&output), response);
        assert!(output.status.success());
    }
}

#[test]
fn ctl_request_rejects_bad_input_before_contacting_a_runtime() {
    let root = tempfile::tempdir().unwrap();
    for (bytes, code) in [
        (
            json!({"method":"tab.new", "params":{}, SECRET:true}).to_string().into_bytes(),
            "invalid_params",
        ),
        (br#"["tab.new",{}]"#.to_vec(), "invalid_params"),
        (br#"{"method":"tab.new","params":null}"#.to_vec(), "invalid_params"),
        (br#"{"method":"events.subscribe","params":{}}"#.to_vec(), "invalid_params"),
        (vec![b' '; 128 * 1024 + 1], "request_too_large"),
    ] {
        let mut child = cli(root.path(), "invalid").arg("--stdin").spawn().unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(!output.status.success());
        assert_eq!(check_output(&output)["error"]["code"], code);
    }
    // The raw body fits, but the authenticated envelope and newline do not.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let endpoint = format!("{} {TOKEN}", listener.local_addr().unwrap().port());
    let params = json!({"method":"tab.new", "params":{"env":{"X":"x".repeat(128 * 1024 - 64)}}});
    let bytes = serde_json::to_vec(&params).unwrap();
    assert!(bytes.len() <= 128 * 1024);
    let mut child = cli(root.path(), &endpoint).arg("--stdin").spawn().unwrap();
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(check_output(&output)["error"]["code"], "request_too_large");
    listener.set_nonblocking(true).unwrap();
    assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);

    for args in [&[][..], &["--stdin", "--file", "body"], &["--env", "KEY=value"]] {
        let output = cli(root.path(), "invalid").args(args).output().unwrap();
        assert!(!output.status.success());
    }
}
