use std::process::Command;

#[test]
fn legacy_json_and_new_formats() {
    // An explicit repo exercises the same command path without local discovery.
    let run = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args(flags)
            .args(["assess", "example/example"])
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
fn pr_ship_rebase_only() {
    let help_out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
        .args(["pr-ship", "--help"])
        .output()
        .unwrap();
    assert!(help_out.status.success());
    let help = String::from_utf8_lossy(&help_out.stdout);
    assert!(help.contains("rebase only"), "{help}");
    assert!(help.contains("[default: rebase]"), "{help}");

    for strategy in ["merge", "squash"] {
        let out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args(["--format", "json", "pr-ship", "example/example", "1", "--strategy", strategy])
            .env("PATH", "/nonexistent")
            .output()
            .unwrap();
        assert!(!out.status.success(), "{strategy}");
        let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(envelope["ok"], false, "{strategy}");
    }
}

#[test]
fn output_args_piped_defaults_to_json() {
    let out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
        .args(["assess", "example/example"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["data"][0]["repo"], "example/example");
}

#[test]
fn doctor_reports_missing_gh_in_json() {
    let out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
        .args(["--format", "json", "doctor"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["ok"], false);
    assert_eq!(envelope["error"]["code"], "command_failed");
}

#[test]
fn capabilities_supports_global_format_flags() {
    for args in [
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

#[test]
fn git_audit_and_sync_empty_match_json_error() {
    for subcmd in ["git-audit", "sync"] {
        let out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
            .args([subcmd, "--owner", "nonexistent-owner-xyz-999", "--format", "json"])
            .env("PATH", "/nonexistent")
            .output()
            .unwrap();
        assert!(!out.status.success(), "{subcmd}");
        let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(envelope["ok"], false, "{subcmd}");
    }
}

#[test]
fn pr_triage_rejects_invalid_repo_slug() {
    let out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
        .args(["pr-triage", "../evil", "1", "--format", "json"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["ok"], false);
}

#[test]
fn format_json_after_subcommand() {
    let out = Command::new(env!("CARGO_BIN_EXE_gh-ops"))
        .args(["assess", "example/example", "--format", "json"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["data"][0]["repo"], "example/example");
}
