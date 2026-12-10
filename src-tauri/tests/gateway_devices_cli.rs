//! Board #237: the devices of a REAL private gateway (its own config root, port and tmux socket path, in
//! the isolated runner), through the real tmm and a device that speaks the Noise road itself: the
//! production door has the books (it announces `device` and `pair`), `tmm gateway pair` mints a code
//! printed once to a terminal, the code pairs once, the device logs in, `tmm gateway devices` lists it and
//! its notice, and `tmm gateway devices revoke` ends its live connection. The gateway's own output never
//! carries the code. Keys and codes are made at run time.
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

const TMM: &str = env!("CARGO_BIN_EXE_tmm");

struct World {
    root: PathBuf,
    port: u16,
    log: Arc<Mutex<String>>,
}

impl World {
    fn new(tag: &str) -> World {
        let root = tmux_mobile::config::test_scratch(&format!("devices-{tag}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cfg/teammux")).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let cfg = format!("host = \"127.0.0.1\"\nport = {port}\ntoken = \"t-237\"\ntmux_socket = \"{}\"\n", root.join("tmux.sock").display());
        std::fs::write(root.join("cfg/teammux/config.toml"), cfg).unwrap();
        World { root, port, log: Arc::default() }
    }
    fn env(&self, c: &mut Command) {
        c.env_clear()
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("cfg"))
            .env("TMM_STATE_DB", self.root.join("state.db"))
            .env("PATH", "/usr/bin:/bin")
            .env("TMUX_TMPDIR", &self.root)
            .env("TMM_GATEWAY_SERVICE", format!("tmux-mobile-gateway-test-237-{}.service", std::process::id()))
            .current_dir(&self.root);
    }
    fn tmm(&self, args: &[&str]) -> (bool, String, String) {
        let mut c = Command::new(TMM);
        self.env(&mut c);
        let out = c.args(args).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    }
    /// `tmm …` in a terminal (`script`): what it printed.
    fn tmm_tty(&self, args: &str) -> String {
        let mut c = Command::new("script");
        self.env(&mut c);
        let out = c.args(["-qec", &format!("{TMM} {args}"), "/dev/null"]).output().expect("this row needs util-linux's script (the runner has it)");
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    }
    fn start(&self) -> Child {
        let mut c = Command::new(TMM);
        self.env(&mut c);
        let mut srv = c.args(["gateway", "start"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let pipes: Vec<Box<dyn std::io::Read + Send>> = vec![Box::new(srv.stdout.take().unwrap()), Box::new(srv.stderr.take().unwrap())];
        for pipe in pipes {
            let (tx, log) = (tx.clone(), self.log.clone());
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
                    let mut l = log.lock().unwrap();
                    l.push_str(&line);
                    l.push('\n');
                    if line.contains("listening on") {
                        let _ = tx.send(());
                    }
                }
            });
        }
        rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap_or_else(|_| panic!("the gateway started: {}", self.log.lock().unwrap()));
        // The local socket is bound beside the TCP listener.
        let sock = self.root.join("cfg/teammux/sock/gateway.sock");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !sock.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(50)); // wait: the gateway binds its local socket, bounded at 10 s
        }
        srv
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn b64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).unwrap()
}

/// The link's `name=` value.
fn param<'a>(link: &'a str, name: &str) -> &'a str {
    let tail = link.split_once('?').unwrap().1;
    tail.split('&').find_map(|kv| kv.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in the link"))
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A device road login: `pair` with (code id, PSK) or `device`. The login answer and the open socket,
/// or why it was refused.
async fn road(port: u16, key: &snow::Keypair, sk: &[u8], pair: Option<(&[u8], [u8; 32])>) -> Result<(serde_json::Value, Ws), String> {
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws")).await.map_err(|e| e.to_string())?;
    let greeting = match ws.next().await {
        Some(Ok(Message::Text(t))) => t.to_string(),
        other => return Err(format!("no greeting: {other:?}")),
    };
    let auth: serde_json::Value = serde_json::from_str::<serde_json::Value>(&greeting).unwrap()["auth"].clone();
    assert_eq!(auth, serde_json::json!(["token", "device", "pair"]), "the production door has the books");
    let prologue = [b"tmm-noise-v1\0".as_slice(), greeting.as_bytes()].concat();
    let (kind, pattern) = if pair.is_some() { ("pair", "Noise_IKpsk2_25519_ChaChaPoly_SHA256") } else { ("device", "Noise_IK_25519_ChaChaPoly_SHA256") };
    let mut b = snow::Builder::new(pattern.parse().unwrap()).local_private_key(&key.private).unwrap().remote_public_key(sk).unwrap().prologue(&prologue).unwrap();
    if let Some((_, psk)) = &pair {
        b = b.psk(2, psk).unwrap();
    }
    let mut hs = b.build_initiator().unwrap();
    let mut buf = vec![0u8; 65535];
    let n = hs.write_message(pair.map(|p| p.0).unwrap_or(&[]), &mut buf).unwrap();
    let hello = serde_json::json!({ "id": 1, "method": "auth", "params": { "kind": kind, "noise": hex::encode(&buf[..n]) } });
    ws.send(Message::Text(hello.to_string().into())).await.unwrap();
    let m2 = loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => {
                let v: serde_json::Value = serde_json::from_str(&t).unwrap();
                break hex::decode(v["noise"].as_str().ok_or(t.to_string())?).unwrap();
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            other => return Err(format!("no message 2: {other:?}")),
        }
    };
    hs.read_message(&m2, &mut buf).map_err(|e| format!("message 2: {e:?}"))?;
    let ts = hs.into_stateless_transport_mode().unwrap();
    let confirmation = noise_frame::seal(&[], |pt, out| ts.write_message(0, pt, out)).unwrap();
    ws.send(Message::Binary(confirmation.into())).await.unwrap();
    loop {
        match ws.next().await {
            Some(Ok(Message::Binary(b))) => {
                let mut nonce = 0;
                let plain = noise_frame::open(&b, |ct, out| { let r = ts.read_message(nonce, ct, out); nonce += 1; r }).unwrap();
                // The wire payload: a tag byte, then JSON plain (0x00) or deflated (0x01).
                let json = match plain[0] {
                    0x00 => plain[1..].to_vec(),
                    _ => {
                        use std::io::Read;
                        let mut out = Vec::new();
                        flate2::read::DeflateDecoder::new(&plain[1..]).read_to_end(&mut out).unwrap();
                        out
                    }
                };
                return Ok((serde_json::from_slice(&json).unwrap(), ws));
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            other => return Err(format!("refused at the confirmation: {other:?}")),
        }
    }
}

#[test]
fn a_real_gateway_pairs_lists_and_revokes_a_device_through_tmm() {
    if Command::new("script").arg("--version").output().is_err() {
        panic!("this row needs util-linux's script (the runner has it)");
    }
    let w = World::new("e2e");
    let mut srv = w.start();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

    let (ok, out, _) = w.tmm(&["gateway", "devices"]);
    assert!(ok && out.contains("no device is paired"), "{out}");
    // Piped: refused, nothing minted.
    let (ok, _, err) = w.tmm(&["gateway", "pair", "--name", "phone"]);
    assert!(!ok && err.contains("printed only to a terminal") && err.contains("Nothing was minted"), "{err}");
    let shown = w.tmm_tty("gateway pair --output json");
    assert!(shown.contains("unknown flag --output"), "never as JSON: {shown}");

    // In a terminal: the link, once.
    let shown = w.tmm_tty(&format!("gateway pair --name phone --address ws://127.0.0.1:{}/ws", w.port));
    let link = shown.lines().find(|l| l.contains("#?addr=")).unwrap_or_else(|| panic!("{shown}")).trim().to_string();
    assert!(shown.contains("works ONCE"), "{shown}");
    let code = b64(param(&link, "pair"));
    let sk = b64(param(&link, "sk"));
    assert_eq!((code.len(), sk.len()), (24, 32));
    let psk = tmux_mobile::server::devices::pairing_psk(&code[8..]);
    let d = snow::Builder::new("Noise_IK_25519_ChaChaPoly_SHA256".parse().unwrap()).generate_keypair().unwrap();

    let (answer, ws) = rt.block_on(road(w.port, &d, &sk, Some((&code[..8], psk)))).unwrap();
    assert_eq!(answer["result"]["authenticated"], true, "{answer}");
    let device = answer["result"]["device"].as_str().unwrap().to_string();
    drop(ws);
    // Single use.
    let other = snow::Builder::new("Noise_IK_25519_ChaChaPoly_SHA256".parse().unwrap()).generate_keypair().unwrap();
    assert!(rt.block_on(road(w.port, &other, &sk, Some((&code[..8], psk)))).is_err(), "the code works once");

    let (ok, out, _) = w.tmm(&["gateway", "devices"]);
    assert!(ok && out.contains(&device) && out.contains("phone") && out.contains("live") && out.contains("admitted by the host"), "{out}");
    assert!(out.contains("phone (") && out.contains("was added by the host"), "the notice: {out}");
    let (_, json_out, _) = w.tmm(&["gateway", "devices", "--output", "json"]);
    let v: serde_json::Value = serde_json::from_str(json_out.trim()).unwrap();
    assert_eq!(v["devices"][0]["id"], device.as_str());

    // The device logs in, and the revoke ends that live connection.
    let (answer, mut ws) = rt.block_on(road(w.port, &d, &sk, None)).unwrap();
    assert_eq!(answer["result"]["device"], device.as_str());
    for (args, want) in [
        (vec!["gateway", "devices", "revoke"], "needs a device id, or --all"),
        (vec!["gateway", "devices", "revoke", "x", "--all"], "not both"),
        (vec!["gateway", "devices", "revoke", "--all", "--with-admitted"], "--with-admitted goes with an id"),
        (vec!["gateway", "devices", "revoke", "--all"], "not confirmed"),
        (vec!["gateway", "devices", "revoke", "nope"], "no device nope"),
        (vec!["gateway", "devices", "admin", "x"], "admin <id> on|off"),
        (vec!["gateway", "devices", "frob"], "gateway devices frob"),
    ] {
        let (ok, _, err) = w.tmm(&args);
        assert!(!ok && err.contains(want), "{args:?}: {err}");
    }
    let (ok, out, err) = w.tmm(&["gateway", "devices", "revoke", &device]);
    assert!(ok && out.contains(&format!("revoked {device}")), "{out}{err}");
    let ended = rt.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                match ws.next().await {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Binary(_) | Message::Text(_))) => continue,
                    _ => return,
                }
            }
        })
        .await
    });
    assert!(ended.is_ok(), "the revoked device's live connection ended");
    assert!(rt.block_on(road(w.port, &d, &sk, None)).is_err(), "and it is refused at its next login");
    let (_, out, _) = w.tmm(&["gateway", "devices"]);
    assert!(out.contains("revoked (person)") && out.contains("was revoked by the host"), "{out}");
    let (ok, out, _) = w.tmm(&["gateway", "devices", "dismiss"]);
    assert!(ok && out.contains("dismissed"), "{out}");

    let _ = srv.kill();
    let _ = srv.wait();
    // The gateway's own output never carried the code, its parts or the device's private key.
    let log = w.log.lock().unwrap().clone();
    for secret in [param(&link, "pair").to_string(), hex::encode(&code), hex::encode(&code[8..]), hex::encode(&d.private)] {
        assert!(!log.contains(&secret), "the gateway's log carries a secret");
    }
}
