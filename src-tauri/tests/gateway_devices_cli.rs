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
        rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap_or_else(|_| panic!("the gateway did not say it was listening within 20 s (its log is withheld)"));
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
    assert!(ok && out.contains("no device is paired"), "gateway devices on a new gateway did not say no device is paired (its output is withheld: it may hold a pairing code, a link or a key)");
    // Piped: refused, nothing minted.
    let (ok, _, err) = w.tmm(&["gateway", "pair", "--name", "phone"]);
    assert!(!ok && err.contains("printed only to a terminal") && err.contains("Nothing was minted"), "a piped gateway pair was not refused with nothing minted (its output is withheld: it may hold a pairing code, a link or a key)");
    let shown = w.tmm_tty("gateway pair --output json");
    assert!(shown.contains("unknown flag --output"), "gateway pair --output json was not refused as an unknown flag (its output is withheld: it may hold a pairing code, a link or a key)");

    // In a terminal: the link, once.
    let shown = w.tmm_tty(&format!("gateway pair --name phone --address ws://127.0.0.1:{}/ws", w.port));
    let link = shown.lines().find(|l| l.contains("#?addr=")).unwrap_or_else(|| panic!("the minter's terminal shows no link line (its output is withheld: it may hold a pairing code, a link or a key)")).trim().to_string();
    assert!(shown.contains("works ONCE"), "the minter's terminal does not say the link works once (its output is withheld: it may hold a pairing code, a link or a key)");
    let code = b64(param(&link, "pair"));
    let sk = b64(param(&link, "sk"));
    assert_eq!((code.len(), sk.len()), (24, 32));
    let psk = tmux_mobile::server::devices::pairing_psk(&code[8..]);
    let d = snow::Builder::new("Noise_IK_25519_ChaChaPoly_SHA256".parse().unwrap()).generate_keypair().unwrap();

    let (answer, ws) = rt.block_on(road(w.port, &d, &sk, Some((&code[..8], psk)))).unwrap_or_else(|_| panic!("the device did not pair with the code (the refusal is withheld)"));
    assert!(answer["result"]["authenticated"] == true, "the pairing's answer is not an authenticated login (its output is withheld: it may hold a pairing code, a link or a key)");
    let device = answer["result"]["device"].as_str().unwrap().to_string();
    drop(ws);
    // Single use.
    let other = snow::Builder::new("Noise_IK_25519_ChaChaPoly_SHA256".parse().unwrap()).generate_keypair().unwrap();
    assert!(rt.block_on(road(w.port, &other, &sk, Some((&code[..8], psk)))).is_err(), "the code works once");

    let (ok, out, _) = w.tmm(&["gateway", "devices"]);
    assert!(ok && out.contains(&device) && out.contains("phone") && out.contains("live") && out.contains("admitted by the host"), "gateway devices does not list the paired device as live and admitted by the host (its output is withheld: it may hold a pairing code, a link or a key)");
    assert!(out.contains("phone (") && out.contains("was added by the host"), "gateway devices does not show the enrolment notice (its output is withheld: it may hold a pairing code, a link or a key)");
    let (_, json_out, _) = w.tmm(&["gateway", "devices", "--output", "json"]);
    let v: serde_json::Value = serde_json::from_str(json_out.trim()).unwrap();
    assert!(v["devices"][0]["id"] == device.as_str(), "the JSON list does not name the paired device first");

    // The device logs in, and the revoke ends that live connection.
    let (answer, mut ws) = rt.block_on(road(w.port, &d, &sk, None)).unwrap_or_else(|_| panic!("the paired device did not log in (the refusal is withheld)"));
    assert!(answer["result"]["device"] == device.as_str(), "the login answer does not name the paired device");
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
        assert!(!ok && err.contains(want), "{args:?}: not refused with the expected words (its output is withheld: it may hold a pairing code, a link or a key)");
    }
    let (ok, out, err) = w.tmm(&["gateway", "devices", "revoke", &device]);
    assert!(ok && out.contains(&format!("revoked {device}")), "the revoke did not say what it revoked (its output is withheld: it may hold a pairing code, a link or a key)");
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
    assert!(out.contains("revoked (person)") && out.contains("was revoked by the host"), "gateway devices does not show the revoke and its notice (its output is withheld: it may hold a pairing code, a link or a key)");
    let (ok, out, _) = w.tmm(&["gateway", "devices", "dismiss"]);
    assert!(ok && out.contains("dismissed"), "gateway devices dismiss did not say dismissed (its output is withheld: it may hold a pairing code, a link or a key)");

    let _ = srv.kill();
    let _ = srv.wait();
    // The gateway's own output never carried the code, its parts or the device's private key.
    let log = w.log.lock().unwrap().clone();
    for secret in [param(&link, "pair").to_string(), hex::encode(&code), hex::encode(&code[8..]), hex::encode(&d.private)] {
        assert!(!log.contains(&secret), "the gateway's log carries a secret");
    }
}

/// A second machine's tmm: its own config root beside the gateway's World (board #250). It never
/// holds the gateway's token: its own config gets its own, and `TMM_TOKEN` is set EMPTY, so only the
/// device road can log it in.
struct Machine {
    root: PathBuf,
    outputs: Vec<String>,
}

impl Machine {
    fn new(w: &World, tag: &str) -> Machine {
        let root = w.root.join(format!("machine-{tag}"));
        std::fs::create_dir_all(root.join("cfg/teammux")).unwrap();
        std::fs::write(root.join("cfg/teammux/config.toml"), "host = \"127.0.0.1\"\nport = 1\ntoken = \"t-other-machine\"\n").unwrap();
        Machine { root, outputs: Vec::new() }
    }
    fn tmm(&mut self, args: &[&str]) -> (Option<i32>, String, String) {
        self.tmm_in(args, None)
    }
    /// `tmm …` with `input` on its stdin (a pipe, not a terminal).
    fn tmm_in(&mut self, args: &[&str], input: Option<&str>) -> (Option<i32>, String, String) {
        let mut child = Command::new(TMM)
            .env_clear()
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("cfg"))
            .env("TMM_STATE_DB", self.root.join("state.db"))
            .env("TMM_TOKEN", "")
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&self.root)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            if let Some(i) = input {
                stdin.write_all(i.as_bytes()).unwrap();
                stdin.write_all(b"\n").unwrap();
            }
        }
        let out = child.wait_with_output().unwrap();
        let (o, e) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
        self.outputs.push(format!("{o}{e}"));
        (out.status.code(), o, e)
    }
    fn keys(&self) -> Vec<String> {
        let mut n: Vec<String> = std::fs::read_dir(self.root.join("cfg/teammux/devices")).map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()).unwrap_or_default();
        n.retain(|n| n.ends_with(".key") || n.contains(".pending-"));
        n
    }
}

/// Board #250 acceptance 1 and 4 (rulings 250-1, 250-3): another machine's tmm pairs with a REAL gateway
/// by `tmm setup --pair <link>`, then runs a command over the device road with no token anywhere; a used
/// code and a link pinning another gateway's key each leave no key file and say one thing; a revoke ends
/// it; a present but unusable key file refuses; no output or log carries a secret, and the same needles
/// DO find the code where it is shown (the minter's terminal) and the key where it is kept (its file).
#[test]
fn another_machines_tmm_pairs_by_link_and_runs_over_the_device_road_until_revoked() {
    let w = World::new("road");
    let mut srv = w.start();
    let addr = format!("ws://127.0.0.1:{}", w.port);
    let mint = || {
        let shown = w.tmm_tty(&format!("gateway pair --name laptop --address {addr}"));
        let link = shown.lines().find(|l| l.contains("#?addr=")).unwrap_or_else(|| panic!("the minter's terminal shows no link line (its output is withheld: it may hold a pairing code, a link or a key)")).trim().to_string();
        (shown, link)
    };
    let (shown, link) = mint();
    let mut b = Machine::new(&w, "b");

    // Before the pairing: no key file, the token road, and the gateway refuses B's (empty) token.
    let (code, _, _) = b.tmm(&["--server", &addr, "project", "list"]);
    assert_eq!(code, Some(3), "no key file: the token road, refused");

    let (code, out, err) = b.tmm(&["setup", "--pair", &link]);
    assert!(code == Some(0), "setup --pair exited {code:?}, not 0 (its output is withheld: it may hold a pairing code, a link or a key)");
    assert!(out.contains(&format!("paired with {addr} as device ")), "setup --pair did not say it paired (its output is withheld: it may hold a pairing code, a link or a key)");
    let file = b.root.join(format!("cfg/teammux/devices/127.0.0.1_{}.key", w.port));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(b.keys(), [format!("127.0.0.1_{}.key", w.port)], "one key file, no pending file");

    // Over the device road: the command runs with no token on this machine.
    let (code, out, err) = b.tmm(&["--server", &addr, "project", "list"]);
    assert!(code == Some(0), "over the device road project list exited {code:?}, not 0 (its output is withheld: it may hold a pairing code, a link or a key)");
    let (_, list, _) = w.tmm(&["gateway", "devices", "--output", "json"]);
    let v: serde_json::Value = serde_json::from_str(list.trim()).unwrap();
    let device = v["devices"][0]["id"].as_str().unwrap().to_string();
    assert!(v["devices"][0]["last_seen"].as_i64().is_some(), "the device has no last_seen after a login (its output is withheld: it may hold a pairing code, a link or a key)");

    // Ruling 250-1 (a): `gateway status` probes this machine's own gateway only; it takes no --server.
    let (ok, _, err) = w.tmm(&["gateway", "status", "--server", &addr]);
    assert!(!ok && err.contains("--server"), "gateway status --server was not refused (its output is withheld: it may hold a pairing code, a link or a key)");

    // Pairing again without --replace refuses on the existing key and writes nothing.
    let (code, _, err) = b.tmm(&["setup", "--pair", &link]);
    assert!(code != Some(0) && err.contains("already paired") && err.contains("--replace"), "a second setup --pair without --replace was not refused on the existing key (its output is withheld: it may hold a pairing code, a link or a key)");

    // A used code, on a third machine: refused in one sentence, no key file.
    let mut c = Machine::new(&w, "c");
    let (code, _, err) = c.tmm(&["setup", "--pair", &link]);
    assert!(code != Some(0) && err.contains("the gateway refused the pairing") && err.contains("mint another"), "a used code was not refused with the one pairing refusal (its output is withheld: it may hold a pairing code, a link or a key)");
    assert!(c.keys().is_empty(), "a refused pairing leaves no key file");
    // A link that pins another gateway's key: the same sentence, no key file, and the code is NOT spent.
    let (_, fresh) = mint();
    let other_sk = {
        use base64::Engine;
        let k = snow::Builder::new("Noise_IK_25519_ChaChaPoly_SHA256".parse().unwrap()).generate_keypair().unwrap();
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&k.public)
    };
    let wrong = fresh.replace(&format!("sk={}", param(&fresh, "sk")), &format!("sk={other_sk}"));
    let (code, _, err) = c.tmm(&["setup", "--pair", &wrong]);
    assert!(code != Some(0) && err.contains("the gateway refused the pairing"), "a link with another gateway's key was not refused with the one pairing refusal (its output is withheld: it may hold a pairing code, a link or a key)");
    assert!(c.keys().is_empty());
    // The stdin form (leader's handoff check on 58f90099): the link is in no process's arguments.
    let args = ["setup", "--pair", "-"];
    assert!(args.iter().all(|a| !a.contains(param(&fresh, "pair"))));
    let (code, out, err) = c.tmm_in(&args, Some(&fresh));
    assert!(code == Some(0), "setup --pair - with the link on stdin exited {code:?}, not 0 (its output is withheld: it may hold a pairing code, a link or a key)");
    let (code, _, err) = Machine::new(&w, "d").tmm_in(&["setup", "--pair", "-"], None);
    assert!(code == Some(5) && err.contains("no link on stdin"), "setup --pair - with an empty stdin exited {code:?}, not 5 with its words (its output is withheld: it may hold a pairing code, a link or a key)");
    // The refusal never repeats the link.
    for o in &c.outputs {
        assert!(!o.contains(param(&fresh, "pair")) && !o.contains(param(&link, "pair")), "an output carries a code");
    }

    // A present but unusable key file refuses by name, and nothing is sent at all: a RECORDING listener
    // stands at an address whose key file is each unusable shape, and counts every connection.
    let good = std::fs::read_to_string(&file).unwrap();
    let rec = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    rec.set_nonblocking(true).unwrap();
    let rec_addr = format!("ws://127.0.0.1:{}", rec.local_addr().unwrap().port());
    let rec_file = b.root.join(format!("cfg/teammux/devices/127.0.0.1_{}.key", rec.local_addr().unwrap().port()));
    let mut v: serde_json::Value = serde_json::from_str(&good).unwrap();
    v["address"] = rec_addr.clone().into();
    let as_rec = v.to_string();
    v["format"] = 2.into();
    let other_format = v.to_string();
    v["format"] = 1.into();
    v["address"] = rec_addr.replace("ws://", "wss://").into();
    let other_address = v.to_string();
    for (text, mode, words) in [("{not json", 0o600, "does not parse"), (other_format.as_str(), 0o600, "has format 2"), (other_address.as_str(), 0o600, "is paired with wss://"), (as_rec.as_str(), 0o644, "0600")] {
        std::fs::write(&rec_file, text).unwrap();
        std::fs::set_permissions(&rec_file, std::fs::Permissions::from_mode(mode)).unwrap();
        let (code, _, err) = b.tmm(&["--server", &rec_addr, "project", "list"]);
        assert!(code == Some(3) && err.contains(words), "{words}: an unusable key file was not refused by name (exit {code:?}) (its output is withheld: it may hold a pairing code, a link or a key)");
        assert!(rec.accept().is_err(), "{words}: nothing connected to the address");
    }
    // The control: with the usable file the same command DOES connect to that listener.
    std::fs::write(&rec_file, &as_rec).unwrap();
    std::fs::set_permissions(&rec_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let _ = b.tmm(&["--server", &rec_addr, "project", "list"]);
    assert!(rec.accept().is_ok(), "the recording listener sees a connection when the key is usable");

    // The revoke ends it: the same command is refused, and nothing falls back to the token.
    let (ok, _, _) = w.tmm(&["gateway", "devices", "revoke", &device]);
    assert!(ok);
    let (code, _, err) = b.tmm(&["--server", &addr, "project", "list"]);
    assert!(code == Some(3) && err.contains("refused this device") && err.contains("--replace"), "after the revoke the device road was not refused as a revoked device (exit {code:?}) (its output is withheld: it may hold a pairing code, a link or a key)");

    let _ = srv.kill();
    let _ = srv.wait();
    // Secrets: the code (as the link writes it, and in hex), its secret half, B's private key (as its
    // file writes it, and in hex). The POSITIVE controls: the minter's terminal shows the code, B's key
    // file holds the key; so the zero below means something.
    let kv: serde_json::Value = serde_json::from_str(&good).unwrap();
    let private_b64 = kv["device_private_key"].as_str().unwrap().to_string();
    let code_bytes = b64(param(&link, "pair"));
    let needles = [param(&link, "pair").to_string(), hex::encode(&code_bytes), hex::encode(&code_bytes[8..]), private_b64.clone(), hex::encode(b64(&private_b64))];
    assert!(shown.contains(&needles[0]), "positive control: the minter's terminal shows the code");
    assert!(good.contains(&needles[3]), "positive control: the key file holds the key");
    let log = w.log.lock().unwrap().clone();
    let mut said: Vec<String> = b.outputs.clone();
    said.extend(c.outputs.clone());
    said.push(log);
    for (i, n) in needles.iter().enumerate() {
        assert!(said.iter().all(|s| !s.contains(n.as_str())), "secret {i} is in an output or the gateway's log");
    }
}
