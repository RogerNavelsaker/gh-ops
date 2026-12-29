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
    let json = run(&["--json"]);
    let data: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(data[0]["repo"], "example/example");
    assert!(data[0]["errors"].is_array());
    let both = run(&["--json", "--robot"]);
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&both.stdout).unwrap(), data);
    let robot = run(&["--robot"]);
    let envelope: serde_json::Value = serde_json::from_slice(&robot.stdout).unwrap();
    assert_eq!(envelope["data"], data);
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
