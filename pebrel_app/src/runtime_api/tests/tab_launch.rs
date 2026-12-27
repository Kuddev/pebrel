use super::*;

/// `tab.new` / `window.create` 的 `shell` 是可选字段。
///
/// 老客户端（升级前的第二份进程、`pebrel ctl tab new`）不带它，必须逐字保持
/// 原行为；带了它的新客户端由驻留实例按 id 解析。注意 `WindowParams` 是
/// `deny_unknown_fields`：**反向**不兼容（新客户端 → 旧驻留实例）会得到一个
/// `invalid_params`，调用方会退回冷启动——这是升级后要重启 Pebrel 的原因。
#[test]
fn tab_and_window_requests_take_an_optional_shell() {
    let tab = RuntimeCommand::from_request(&ApiRequest::new(
        "token".into(),
        "tab.new",
        json!({ "cwd": "D:\\work", "shell": "wsl:Ubuntu" }),
    ))
    .expect("tab.new with shell parses");
    assert!(matches!(
        tab,
        RuntimeCommand::NewTab { shell_id: Some(ref id), .. } if id == "wsl:Ubuntu"
    ));

    let plain = RuntimeCommand::from_request(&ApiRequest::new(
        "token".into(),
        "tab.new",
        json!({ "cwd": "D:\\work" }),
    ))
    .expect("tab.new without shell still parses");
    assert!(matches!(plain, RuntimeCommand::NewTab { shell_id: None, .. }));

    let window = RuntimeCommand::from_request(&ApiRequest::new(
        "token".into(),
        "window.create",
        json!({ "shell": "wsl:Ubuntu" }),
    ))
    .expect("window.create with shell parses");
    assert!(matches!(
        window,
        RuntimeCommand::NewWindow { shell_id: Some(ref id), .. } if id == "wsl:Ubuntu"
    ));
}

#[test]
fn tab_new_preserves_direct_argv_and_rejects_invalid_launch_requests() {
    let argv = json!(["program with spaces", "--flag", "", "$(literal)", "two words"]);
    let command = RuntimeCommand::from_request(&ApiRequest::new(
        "token".into(),
        "tab.new",
        json!({"window_id": 7, "cwd": "/project", "argv": argv}),
    ))
    .unwrap();
    let RuntimeCommand::NewTab { window_id, cwd, command: Some(command), .. } = command else {
        panic!("direct command was discarded");
    };
    assert_eq!(window_id, Some(7));
    assert_eq!(cwd, Some(PathBuf::from("/project")));
    assert_eq!(command.program(), "program with spaces");
    assert_eq!(command.args(), ["--flag", "", "$(literal)", "two words"]);
    for params in [
        json!({"argv": []}),
        json!({"argv": [""]}),
        json!({"argv": [" \t"]}),
        json!({"argv": ["sh\n"]}),
        json!({"argv": ["sh", "a\u{0}b"]}),
        json!({"argv": "sh -c true"}),
        json!({"argv": ["sh"], "shell": "bash"}),
        json!({"argv": vec!["sh"; 257]}),
        json!({"argv": ["sh", &"a".repeat(MAX_PROMPT_BYTES)]}),
    ] {
        let error = RuntimeCommand::from_request(&ApiRequest::new(
            "token".into(),
            "tab.new",
            params.clone(),
        ))
        .unwrap_err();
        assert_eq!(error.code, "invalid_params", "{params}");
    }
    let old = RuntimeCommand::from_request(&ApiRequest::new("token".into(), "tab.new", json!({})))
        .unwrap();
    assert!(matches!(old, RuntimeCommand::NewTab { command: None, shell_id: None, .. }));
    let window = RuntimeCommand::from_request(&ApiRequest::new(
        "token".into(),
        "window.create",
        json!({"argv": ["sh"]}),
    ))
    .unwrap_err();
    assert_eq!(window.code, "invalid_params");
}

#[test]
fn tab_new_focused_window_and_transient_env_are_validated_and_redacted() {
    let secret = "runtime-fixture-secret-value";
    let request = ApiRequest::new(
        "token".into(),
        "tab.new",
        json!({
            "window_target": "focused_existing",
            "argv": ["provider", "--resume"],
            "env": {"PROVIDER_TOKEN": secret, "LOCALE": "日本語"}
        }),
    );
    let command = RuntimeCommand::from_request(&request).expect("new fields parse");
    let RuntimeCommand::NewTab { window_target, env, .. } = &command else { panic!() };
    assert!(matches!(window_target, Some(command::WindowTarget::FocusedExisting)));
    assert!(!format!("{request:?}").contains(secret));
    assert_eq!(env.0["PROVIDER_TOKEN"], secret);
    assert!(!format!("{command:?}").contains(secret), "Debug output must redact values");

    for params in [
        json!({"window_target":"focused_existing", "window_id":4}),
        json!({"window_target":"any"}),
        json!({"window_target":"focused_existing", "cwd":"/guest", "host_cwd":std::env::current_dir().unwrap()}),
        json!({"env":secret}),
        json!({"env":null}),
        json!({"env":{"TOKEN": 1234}}),
        json!({"env":{"PEBREL_PREDICTION_ENDPOINT":secret}}),
        json!({"env":{"NEBULA_NATIVE_RESULTS":secret}}),
        json!({"env":{"":secret}}),
        json!({"env":{"TOKEN": format!("{secret}\0")}}),
        json!({"env":{"TOKEN":secret}, "unknown":true}),
        json!({"env":{"PEBREL_RUNTIME_ENDPOINT":"forged"}}),
        json!({"env":{"BAD=NAME":"x"}}),
        json!({"env":{"TOKEN":"x\0y"}}),
        json!({"env":(0..65).map(|i| (format!("K{i}"), json!("v"))).collect::<serde_json::Map<_,_>>() }),
        json!({"env":{"TOKEN": "x".repeat(16 * 1024)}}),
    ] {
        let error =
            RuntimeCommand::from_request(&ApiRequest::new("token".into(), "tab.new", params))
                .unwrap_err();
        assert_eq!(error.code, "invalid_params");
        assert!(!error.message.contains(secret));
    }
}

#[test]
fn tab_new_preserves_and_validates_the_callers_native_directory_alternative() {
    let host = tempfile::tempdir().unwrap();
    let parse =
        |params| RuntimeCommand::from_request(&ApiRequest::new("token".into(), "tab.new", params));
    let command = parse(json!({"cwd": "/home/guest/project", "host_cwd": host.path()})).unwrap();
    let RuntimeCommand::NewTab { cwd, host_cwd, .. } = command else {
        panic!("expected tab launch")
    };
    assert_eq!(cwd, Some(PathBuf::from("/home/guest/project")));
    assert_eq!(host_cwd.as_deref(), Some(host.path()));
    for params in [
        json!({"host_cwd": host.path()}),
        json!({"cwd": null, "host_cwd": host.path()}),
        json!({"cwd": "", "host_cwd": host.path()}),
        json!({"cwd": "relative", "host_cwd": host.path()}),
        json!({"cwd": "//server/share", "host_cwd": host.path()}),
        json!({"cwd": "/bad\npath", "host_cwd": host.path()}),
        json!({"cwd": "/guest", "host_cwd": "relative"}),
        json!({"cwd": "bad\u{0}path"}),
        json!({"cwd": "/guest", "host_cwd": format!("{}\0suffix", host.path().display())}),
    ] {
        assert_eq!(parse(params).unwrap_err().code, "invalid_params");
    }
}

#[test]
fn tab_new_environment_limits_count_utf8_bytes_and_allow_empty_values() {
    let parse = |env| {
        RuntimeCommand::from_request(&ApiRequest::new(
            "token".into(),
            "tab.new",
            json!({"env": env}),
        ))
    };
    let value = "é".repeat(8191);
    assert!(parse(json!({"AB":value})).is_ok());
    assert_eq!(parse(json!({"ABC":value})).unwrap_err().code, "invalid_params");
    let entries = (0..64).map(|i| (format!("K{i}"), json!(""))).collect::<serde_json::Map<_, _>>();
    assert!(parse(Value::Object(entries)).is_ok());
    let case_insensitive = cfg!(windows);
    assert_eq!(parse(json!({"Path":"one","PATH":"two"})).is_err(), case_insensitive);
    assert_eq!(parse(json!({"Pebrel_Prediction_Token":"x"})).is_err(), case_insensitive);
    assert_eq!(parse(json!({"nebula_native_results":"x"})).is_err(), case_insensitive);
}

#[cfg(feature = "gpui-shell")]
#[test]
fn tab_new_extensions_match_the_advertised_schema() {
    let schema: Value =
        serde_json::from_str(include_str!("../../../../docs/runtime-api-v1.schema.json")).unwrap();
    let defs = &schema["$defs"];
    let props = &defs["tab_new_params"]["properties"];
    assert_eq!(props["env"]["maxProperties"], 64);
    assert_eq!(props["env"]["additionalProperties"]["type"], "string");
    assert_eq!(props["window_target"]["enum"], json!(["focused_existing", null]));
    assert!(defs["tab_target_params"]["properties"].get("env").is_none());
    let described = runtime_description();
    for feature in ["tab.new.window_target.focused_existing", "tab.new.env"] {
        assert!(described["features"].as_array().unwrap().iter().any(|item| item == feature));
    }
}

#[cfg(feature = "gpui-shell")]
#[test]
fn tab_new_loopback_validates_before_dispatch_and_omits_secrets_from_replies() {
    const TOKEN: &str = "0123456789abcdef0123456789abcdef";
    const SECRET: &str = "loopback-tab-test-secret";
    for valid in [false, true] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        let overlay = if valid { json!({"PROVIDER_TOKEN":SECRET}) } else { json!(SECRET) };
        let request = ApiRequest::new(
            TOKEN.into(),
            "tab.new",
            json!({
                "window_target":"focused_existing", "env":overlay, "argv":["provider"]
            }),
        );
        writeln!(client, "{}", serde_json::to_string(&request).unwrap()).unwrap();
        let sink = EventSink::Callback(Arc::new(move |event| {
            assert!(valid, "invalid overlays must never reach dispatch");
            let RuntimeCallback::Control(dispatch) = event else { panic!() };
            let RuntimeCommand::NewTab { env, .. } = &dispatch.command else { panic!() };
            assert!(env.0["PROVIDER_TOKEN"] == SECRET);
            dispatch.respond(Ok(json!({"action":{"window_id":1,"pane_id":2},"snapshot":{}})));
        }));
        handle_connection(server, TOKEN, &sink, &RuntimeHub::new()).unwrap();
        let mut reply = String::new();
        BufReader::new(client).read_line(&mut reply).unwrap();
        assert!(!reply.contains(SECRET) && !reply.contains(TOKEN));
        let response: ApiResponse = serde_json::from_str(&reply).unwrap();
        assert_eq!(response.id, request.id);
        assert_eq!(response.ok, valid);
        if !valid {
            assert_eq!(response.error.unwrap().code, "invalid_params");
        }
    }
}
