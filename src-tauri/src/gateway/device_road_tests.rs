//! Board #250 ruling 250-1 (c) and 250-4: what `pair` ends in when the gateway goes quiet, against a
//! hand-made responder (snow) on a real socket. Keys and codes are made at run time.
use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

/// What the fake gateway does after reading message 1.
#[derive(Clone)]
enum After {
    /// Answers message 2, reads the confirmation, then closes without an answer.
    CloseAfterConfirmation,
    /// Never answers message 1 (holds the attempt open): the deadline falls BEFORE the confirmation.
    Stall,
    /// Answers message 2, reads the confirmation, then says nothing: the deadline falls AFTER it.
    StallAfterConfirmation,
    /// Answers, authenticated, as an enrolment of `dev1`; first it puts a directory where the key file
    /// goes, so the install after the answer fails (the given path).
    AnswerWithKeyPlaceTaken(std::path::PathBuf),
}

fn random<const N: usize>() -> [u8; N] {
    use rand::RngCore;
    let mut k = [0u8; N];
    rand::thread_rng().fill_bytes(&mut k);
    k
}

/// A one-connection fake gateway; returns its address and its static key pair's public half.
async fn gateway(after: After, secret: [u8; 16]) -> (String, [u8; 32], tokio::task::JoinHandle<()>) {
    let s = snow::Builder::new(crate::server::noise::IKPSK2.parse().unwrap()).generate_keypair().unwrap();
    let public: [u8; 32] = s.public.clone().try_into().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let addr = format!("ws://127.0.0.1:{port}");
    let task = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let greeting = serde_json::json!({ "server_nonce": hex::encode(random::<16>()), "e2e": 2, "version": 1, "auth": ["token", "device", "pair"] }).to_string();
        ws.send(Message::Text(greeting.clone().into())).await.unwrap();
        let Some(Ok(Message::Text(t))) = ws.next().await else { return };
        if let After::Stall = &after {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await; // wait: holds the attempt open while the row runs
            return;
        }
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        let m1 = hex::decode(v["params"]["noise"].as_str().unwrap()).unwrap();
        let mut hs = snow::Builder::new(crate::server::noise::IKPSK2.parse().unwrap())
            .local_private_key(&s.private).unwrap()
            .prologue(&crate::server::noise_prologue(&greeting)).unwrap()
            .build_responder().unwrap();
        let mut buf = vec![0u8; 65535];
        hs.set_psk(2, &crate::server::devices::pairing_psk(&secret)).unwrap();
        hs.read_message(&m1, &mut buf).unwrap();
        let n = hs.write_message(&[], &mut buf).unwrap();
        ws.send(Message::Text(serde_json::json!({ "noise": hex::encode(&buf[..n]) }).to_string().into())).await.unwrap();
        let _confirmation = ws.next().await;
        if let After::AnswerWithKeyPlaceTaken(dir) = &after {
            std::fs::create_dir_all(dir.join(format!("127.0.0.1_{port}.key"))).unwrap();
            let ts = hs.into_stateless_transport_mode().unwrap();
            let answer = serde_json::json!({ "result": { "authenticated": true, "device": "dev1" } }).to_string();
            let sealed = noise_frame::seal(&crate::server::encode_wire_payload(&answer), |p, out| ts.write_message(0, p, out)).unwrap();
            ws.send(Message::Binary(sealed.into())).await.unwrap();
            let _ = ws.next().await;
            return;
        }
        if let After::StallAfterConfirmation = &after {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await; // wait: holds the session open while the row runs
        }
        let _ = ws.close(None).await;
    });
    (addr, public, task)
}

fn link(addr: &str, public: &[u8; 32], secret: &[u8; 16]) -> String {
    use base64::Engine;
    let e = |b: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
    let code = [random::<8>().as_slice(), secret.as_slice()].concat();
    super::super::link::pairing_link(addr, &e(&code), &e(public), "").unwrap()
}

fn files(cfg: &Path) -> Vec<String> {
    std::fs::read_dir(cfg.join("devices")).map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| !n.ends_with(".lock")).collect()).unwrap_or_default()
}

#[tokio::test]
async fn no_answer_after_the_confirmation_says_it_cannot_tell_and_keeps_no_key() {
    let cfg = crate::config::test_scratch("device-road-quiet");
    let secret = random::<16>();
    let (addr, public, task) = gateway(After::CloseAfterConfirmation, secret).await;
    let Err(why) = pair(&cfg, &link(&addr, &public, &secret), false, std::time::Duration::from_secs(5)).await else { panic!("no answer is not a pairing") };
    assert!(why == format!("the pairing's answer did not arrive: {addr} may have enrolled this machine; on its host run tmm gateway devices and revoke the device paired just now if it is listed, then mint another code"), "a close after the confirmation did not give the cannot-tell words");
    assert!(files(&cfg).is_empty(), "no key file and no pending file: {:?}", files(&cfg));
    task.await.unwrap();
}

#[tokio::test]
async fn a_second_attempt_for_the_address_refuses_while_the_first_runs_and_writes_nothing() {
    let cfg = crate::config::test_scratch("device-road-two");
    let secret = random::<16>();
    let (addr, public, task) = gateway(After::Stall, secret).await;
    let l = link(&addr, &public, &secret);
    let first = tokio::spawn({
        let (cfg, l) = (cfg.clone(), l.clone());
        async move { pair(&cfg, &l, false, std::time::Duration::from_secs(3)).await.err() }
    });
    // The first holds the lock once its pending file is there.
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while files(&cfg).is_empty() && tokio::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await; // wait: the first attempt writes its pending file, bounded at 5 s
    }
    let pending = files(&cfg);
    assert_eq!(pending.len(), 1, "{pending:?}");
    let Err(why) = pair(&cfg, &l, false, std::time::Duration::from_secs(3)).await else { panic!("the second attempt refuses") };
    assert!(why == format!("another tmm setup --pair for {addr} is running: wait for it to end"), "the second attempt was not refused at the lock");
    assert_eq!(files(&cfg), pending, "the second attempt touched nothing");
    let first = first.await.unwrap();
    assert!(first == Some(format!("{addr} did not answer the pairing in time, and this tmm had not confirmed it: nothing was enrolled; try again, or mint another code if this one has expired")), "a deadline BEFORE the confirmation: nothing was enrolled, said as that");
    assert!(files(&cfg).is_empty(), "and leaves no file");
    task.abort();
}

#[tokio::test]
async fn a_deadline_after_the_confirmation_began_says_it_cannot_tell() {
    let cfg = crate::config::test_scratch("device-road-late");
    let secret = random::<16>();
    let (addr, public, task) = gateway(After::StallAfterConfirmation, secret).await;
    let Err(why) = pair(&cfg, &link(&addr, &public, &secret), false, std::time::Duration::from_secs(2)).await else { panic!("no answer is not a pairing") };
    assert!(why.starts_with("the pairing's answer did not arrive:"), "a deadline after the confirmation did not give the cannot-tell words");
    assert!(files(&cfg).is_empty());
    task.abort();
}

#[tokio::test]
async fn an_install_that_fails_after_the_answer_says_the_gateway_enrolled_the_device() {
    let cfg = crate::config::test_scratch("device-road-enrolled");
    let secret = random::<16>();
    let (addr, public, task) = gateway(After::AnswerWithKeyPlaceTaken(cfg.join("devices")), secret).await;
    let Err(why) = pair(&cfg, &link(&addr, &public, &secret), false, std::time::Duration::from_secs(5)).await else { panic!("a key that is not installed is not a pairing") };
    assert!(why == format!("{addr} enrolled this machine as device dev1, but its key could not be installed here (the device key could not be put in place): on its host run tmm gateway devices revoke dev1, then pair again"), "an install failing after the answer did not give the enrolled-not-installed words");
    assert!(!why.contains("did not arrive"));
    let left = std::fs::read_dir(cfg.join("devices")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.contains(".pending-")).count();
    assert_eq!(left, 0, "no pending file");
    assert!(std::fs::metadata(cfg.join("devices").join(format!("{}.key", addr.trim_start_matches("ws://").replace(':', "_")))).unwrap().is_dir(), "no key file: the place is still the test's directory");
    task.await.unwrap();
}
