use std::process::Command;

#[test]
fn legacy_json_and_new_formats() {
    // An explicit repo exercises the same command path without local discovery.
    let run = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args(["assess", "example/example"])
            .args(flags)
            .env("PATH", "/nonexistent")
            .output()
            .unwrap()
    };
    let json = run(&["--format", "json"]);
    let json_envelope: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(json_envelope["ok"], true);
    assert_eq!(json_envelope["data"][0]["repo"], "example/example");
    assert!(json_envelope["data"][0]["errors"].is_array());
    let robot = run(&["--robot"]);
    let envelope: serde_json::Value = serde_json::from_slice(&robot.stdout).unwrap();
    assert_eq!(envelope["data"], json_envelope["data"]);
    let toon = run(&["--format", "toon"]);
    assert!(String::from_utf8(toon.stdout).unwrap().starts_with("ok: true\ndata:"));
}

#[test]
fn completions_cover_existing_commands() {
    for shell in ["bash", "zsh", "fish", "nushell", "power-shell"] {
        let output = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args(["completions", shell]).output().unwrap();
        assert!(output.status.success(), "{shell}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("pr-triage"), "{shell}");
    }
}

#[test]
fn pr_ship_help_documents_rebase_default_and_merge_option() {
    let output = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
        .args(["pr-ship", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("defaults to rebase"), "{help}");
    assert!(help.contains("[default: rebase]"), "{help}");
}

#[test]
fn capabilities_supports_global_format_flags() {
    for args in [
        ["capabilities", "--format", "json"].as_slice(),
        ["--format", "json", "capabilities"].as_slice(),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}");
        let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(envelope["ok"], true, "{args:?}");
        assert!(envelope["data"]["commands"].is_array(), "{args:?}");
    }

    for args in [
        ["capabilities", "--format", "table"].as_slice(),
        ["--format", "table", "capabilities"].as_slice(),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}");
        assert!(!output.stdout.is_empty(), "{args:?}");
    }
}
