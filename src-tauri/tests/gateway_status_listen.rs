//! Board #222: `tmm gateway status`'s `listen` line is the RUNNING gateway's own answer for the address its
//! listener bound, through the REAL tmm and a real private gateway (its own config root, port and tmux socket path,
//! in the isolated runner). The defect, measured by validator on #216 (note 19): a foreground start with HOST=0.0.0.0
//! inherited bound every interface while the line printed the file's 127.0.0.1.
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

const TMM: &str = env!("CARGO_BIN_EXE_tmm");

struct World {
    root: PathBuf,
    port: u16,
}

impl World {
    fn new(tag: &str) -> World {
        let root = tmux_mobile::config::test_scratch(&format!("status-listen-{tag}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cfg/teammux")).unwrap();
        // A FREE port, never a fixed one (board #476).
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let cfg = format!("host = \"127.0.0.1\"\nport = {port}\ntoken = \"t-222\"\ntmux_socket = \"{}\"\n", root.join("tmux.sock").display());
        std::fs::write(root.join("cfg/teammux/config.toml"), cfg).unwrap();
        World { root, port }
    }
    fn cmd(&self, extra: &[(&str, &str)]) -> Command {
        let mut c = Command::new(TMM);
        c.env_clear()
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("cfg"))
            .env("PATH", "/usr/bin:/bin")
            .env("TMM_GATEWAY_SERVICE", format!("tmux-mobile-gateway-test-222-{}.service", std::process::id()))
            .current_dir(&self.root);
        for (k, v) in extra {
            c.env(k, v);
        }
        c
    }
    /// Starts the gateway and returns once its listening line is printed (at most 20 s).
    fn start(&self, args: &[&str], extra: &[(&str, &str)]) -> Child {
        let mut srv = self.cmd(extra).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let pipes: Vec<Box<dyn std::io::Read + Send>> = vec![Box::new(srv.stdout.take().unwrap()), Box::new(srv.stderr.take().unwrap())];
        for pipe in pipes {
            let tx = tx.clone();
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        }
        let (mut log, until) = (String::new(), std::time::Instant::now() + std::time::Duration::from_secs(20));
        while !log.contains("listening on") {
            match rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) {
                Ok(line) => {
                    log.push_str(&line);
                    log.push('\n');
                }
                Err(_) => break,
            }
        }
        assert!(log.contains("listening on"), "the gateway started: {log}");
        srv
    }
    /// The `listen` and `gateway` lines of `tmm gateway status`, run with NO override in its own environment.
    fn status(&self) -> (String, String) {
        let out = self.cmd(&[]).args(["gateway", "status"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let line = |k: &str| text.lines().find(|l| l.starts_with(k)).unwrap_or_default().to_string();
        (line("gateway "), line("listen "))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn stop(mut srv: Child) {
    let _ = srv.kill();
    let _ = srv.wait();
}

#[test]
fn the_status_names_the_address_the_running_gateway_bound() {
    let w = World::new("bound");
    let p = w.port;
    // A foreground start with HOST overriding the file: the line names what it bound, the file's address, and why.
    let srv = w.start(&["gateway", "start"], &[("HOST", "0.0.0.0")]);
    let (gateway, listen) = w.status();
    assert!(gateway.contains("answering"), "{gateway}");
    assert_eq!(listen, format!("listen    0.0.0.0:{p} \u{2014} the address this gateway bound; config.toml says 127.0.0.1:{p} (the file may have changed after it started, or HOST, PORT or TLS may have been set when it started); a start that reads only the file binds the file's address: the service by tmm gateway restart, a gateway started by hand by stopping it and starting it without those variables"));
    stop(srv);
    // The service's start reads the file alone, so the same HOST changes nothing: the line is unchanged.
    let srv = w.start(&["gateway", "start", "--service"], &[("HOST", "0.0.0.0")]);
    let (gateway, listen) = w.status();
    assert!(gateway.contains("answering"), "{gateway}");
    assert_eq!(listen, format!("listen    127.0.0.1:{p}"));
    stop(srv);
    // Nothing running: the configured address, said to be that.
    let (_, listen) = w.status();
    assert_eq!(listen, format!("listen    127.0.0.1:{p} (configured; no running gateway of ours said where it listens)"));
}
