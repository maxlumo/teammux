//! Board #243 (ruling 243-1): `tmm gateway rotate-token`'s refusals, through the real binary, each with
//! nothing written: TOKEN set in the environment, and stdout that is not a terminal (this test's pipe).
#![cfg(unix)]

use std::process::Command;

#[test]
fn rotate_token_refuses_with_token_set_and_without_a_terminal_and_writes_nothing() {
    let top = tmux_mobile::config::test_scratch("rotate-token-cli");
    let _ = std::fs::remove_dir_all(&top);
    let cfg = top.join("cfg/teammux");
    std::fs::create_dir_all(&cfg).unwrap();
    let file = cfg.join("config.toml");
    let text = "port = 19943\nhost = \"0.0.0.0\"\ntoken = \"t-before\"\n";
    std::fs::write(&file, text).unwrap();
    let run = |env: &[(&str, &str)]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tmm"));
        c.args(["gateway", "rotate-token"]).env_clear().env("HOME", &top).env("XDG_CONFIG_HOME", top.join("cfg")).env("PATH", "/usr/bin:/bin").env("TMUX_TMPDIR", &top);
        for (k, v) in env {
            c.env(k, v);
        }
        c.output().unwrap()
    };
    let with_token = run(&[("TOKEN", "t-env")]);
    assert!(!with_token.status.success());
    assert!(String::from_utf8_lossy(&with_token.stderr).contains("TOKEN is set in this environment"), "{with_token:?}");
    let piped = run(&[]);
    assert!(!piped.status.success());
    let err = String::from_utf8_lossy(&piped.stderr);
    assert!(err.contains("printed only to a terminal") && err.contains("Nothing was written"), "{err}");
    assert!(!String::from_utf8_lossy(&piped.stdout).contains("t-before"), "no token on the pipe");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "nothing was written");
    let _ = std::fs::remove_dir_all(&top);
}

/// Ruling 243-4 (D), (E): in a terminal (`script`), an address the link or its QR cannot carry is refused with
/// the file byte-identical and no prompt, and the refusal echoes nothing of what was given.
#[test]
fn in_a_terminal_an_unusable_address_is_refused_before_the_write_and_never_echoed() {
    if std::process::Command::new("script").arg("--version").output().is_err() { panic!("this row needs util-linux's script (the runner has it)"); }
    let top = tmux_mobile::config::test_scratch("rotate-token-pty");
    let _ = std::fs::remove_dir_all(&top);
    let cfg = top.join("cfg/teammux");
    std::fs::create_dir_all(&cfg).unwrap();
    let file = cfg.join("config.toml");
    let text = "port = 19944\nhost = \"127.0.0.1\"\ntoken = \"t-before\"   # mine\n";
    std::fs::write(&file, text).unwrap();
    let long = format!("wss://h/{}/ws", "p".repeat(3000));
    for address in ["ws://h:70000/ws", "ws://h:0/ws", long.as_str(), "https://h/#?addr=x&token=MARK-F&socket=", "ws://h/ws?token=MARK-Q", "ws://MARK-U:pw@h/ws"] {
        let cmd = format!("{} gateway rotate-token --address '{address}'", env!("CARGO_BIN_EXE_tmm"));
        let out = std::process::Command::new("script").args(["-qec", &cmd, "/dev/null"]).env_clear()
            .env("HOME", &top).env("XDG_CONFIG_HOME", top.join("cfg")).env("PATH", "/usr/bin:/bin").env("TMUX_TMPDIR", &top).output().unwrap();
        let shown = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let what = &address[..address.len().min(40)];
        assert!(shown.contains("Nothing was written"), "{what}: {shown}");
        assert!(!shown.contains("[y/N]"), "{what}: no prompt");
        assert!(!shown.contains("MARK") && !shown.contains("t-before"), "{what}: nothing echoed");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "{what}: the file byte-identical");
    }
    // Ruling 243-7 (2): validator's note 37 file (no top-level token, CRLF endings, an unrelated table) is refused
    // with nothing written and no prompt: the command never inserts.
    let none = "port = 19944\r\nhost = \"127.0.0.1\"\r\n\r\n[mine]\r\nnote = \"keep\"\r\n";
    std::fs::write(&file, none).unwrap();
    let cmd = format!("{} gateway rotate-token --address ws://h:9899", env!("CARGO_BIN_EXE_tmm"));
    let out = std::process::Command::new("script").args(["-qec", &cmd, "/dev/null"]).env_clear()
        .env("HOME", &top).env("XDG_CONFIG_HOME", top.join("cfg")).env("PATH", "/usr/bin:/bin").env("TMUX_TMPDIR", &top).output().unwrap();
    let shown = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(shown.contains("has no token to replace") && shown.contains("nothing was written") && !shown.contains("[y/N]"), "{shown}");
    assert_eq!(std::fs::read(&file).unwrap(), none.as_bytes(), "the file byte-identical");
    let _ = std::fs::remove_dir_all(&top);
}
