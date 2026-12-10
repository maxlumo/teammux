//! Board #111: the page doors on a real project (real tmux for the session,
//! a managed home, the test store), and the cap through the existing scope door.

use super::super::download::handle_http_download;
use super::super::hub_rpc::handle_hub_request;
use super::super::rpc::handle_request;
use super::super::test_util::req;
use serde_json::{json, Value};
use std::sync::Arc;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

struct Rig {
    session: String,
    ws: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        // The session ends with the test's private server.
        let _ = std::fs::remove_dir_all(&self.ws);
    }
}

impl Rig {
    fn start(server: &PrivateTmux, tag: &str) -> Option<Rig> {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-{tag}-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch(&format!("tmm-{tag}-ws"));
        std::fs::create_dir_all(&ws).unwrap();
        let ws = ws.canonicalize().unwrap();
        let ok = server.run(&["new-session", "-d", "-s", &session, "-n", "keep", "-c", &ws.to_string_lossy(), "bash --norc --noprofile"]).is_ok();
        if !ok {
            eprintln!("no tmux server — skipping");
            return None;
        }
        let rig = Rig { session, ws };
        crate::projects::adopt(&rig.session, Some(tag)).expect("adopt project");
        let home = rig.ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "true", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
        Some(rig)
    }
    fn call(&self, method: &str, mut params: Value) -> Result<Value, String> {
        params["session"] = json!(self.session);
        let r = handle_request(&req(method, params), &crate::server::keys::test_doors());
        match r.error {
            Some(e) => Err(e.message),
            None => Ok(r.result.unwrap_or(Value::Null)),
        }
    }
    fn dashboard(&self) -> Value {
        let r = handle_hub_request(&req("hub_dashboard", json!({ "session": self.session })), None);
        r.result.unwrap_or_else(|| panic!("hub_dashboard: {:?}", r.error.map(|e| e.message)))
    }
    fn bundle(&self, html: &str) -> String {
        let dir = self.ws.join("work/page");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), html).unwrap();
        std::fs::write(dir.join("style.css"), "h1{color:red}").unwrap();
        dir.to_string_lossy().into_owned()
    }
}

async fn get(target: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut client, server) = tokio::io::duplex(1 << 16);
    client.write_all(format!("GET {target} HTTP/1.1\r\nHost: h\r\n\r\n").as_bytes()).await.unwrap();
    handle_http_download(server, "127.0.0.1:1".parse().unwrap(), Arc::new(crate::server::keys::test_doors())).await;
    let mut out = String::new();
    client.read_to_string(&mut out).await.unwrap();
    out
}

#[test]
fn a_published_page_is_the_dashboards_head_and_loads_with_its_door() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "page-rpc");
    let Some(rig) = Rig::start(&server, "page-rpc") else { return };
    assert_eq!(rig.dashboard()["page"], Value::Null, "no page yet");
    let dir = rig.bundle("<h1>hello</h1>");
    let r = rig.call("page_publish", json!({ "dir": dir, "who": "dev" })).unwrap();
    assert_eq!((r["rev"].as_u64(), r["files"].as_u64(), r["by"].as_str()), (Some(1), Some(2), Some("dev")));
    let head = rig.dashboard()["page"].clone();
    assert_eq!((head["rev"].as_u64(), head["by"].as_str()), (Some(1), Some("dev")));
    assert!(head["at"].as_u64().is_some());
    assert!(head.get("html").is_none(), "the dashboard read carries only the head");
    let page = rig.call("page_load", json!({})).unwrap()["page"].clone();
    assert_eq!(page["html"], "<h1>hello</h1>");
    assert_eq!(page["dir"], format!("{}/.tmm/dashboard/1", rig.ws.display()));
    let base = page["base"].as_str().unwrap().to_string();
    assert!(base.starts_with("/dl/s/") && base.ends_with("/.tmm/dashboard/1/"), "{base}");
    // The page's own file and a project file by `../../../`, through the ONE scope door.
    std::fs::create_dir_all(rig.ws.join("EP/out")).unwrap();
    std::fs::write(rig.ws.join("EP/out/cover.png"), "PNG").unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let css = rt.block_on(get(&format!("{base}style.css")));
    assert!(css.starts_with("HTTP/1.1 200 OK\r\n") && css.contains("Content-Type: text/css") && css.ends_with("h1{color:red}"), "{css}");
    let project_root = base.trim_end_matches(".tmm/dashboard/1/");
    let png = rt.block_on(get(&format!("{project_root}EP/out/cover.png")));
    assert!(png.starts_with("HTTP/1.1 200 OK\r\n") && png.ends_with("PNG"), "{png}");
    let doc = rt.block_on(get(&format!("{base}index.html")));
    assert!(doc.starts_with("HTTP/1.1 403"), "never a document off the door: {doc}");
}

/// Board #112: `page_load` with a revision serves a live one (here the retired first, whose
/// cap is signed for less than the door's lifetime), answers `gone` for one that is not live,
/// and refuses a rev that is not a number.
#[test]
fn page_load_of_a_revision_serves_a_live_one_and_says_gone_otherwise() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "page-rpc-rev");
    let Some(rig) = Rig::start(&server, "page-rpc-rev") else { return };
    let dir = rig.bundle("<h1>one</h1>");
    rig.call("page_publish", json!({ "dir": dir, "who": "dev" })).unwrap();
    std::fs::write(std::path::Path::new(&dir).join("index.html"), "<h1>two</h1>").unwrap();
    rig.call("page_publish", json!({ "dir": dir, "who": "dev" })).unwrap();
    let cur = rig.call("page_load", json!({ "rev": 2 })).unwrap();
    assert_eq!((cur["page"]["rev"].as_u64(), cur["page"]["html"].as_str()), (Some(2), Some("<h1>two</h1>")));
    let old = rig.call("page_load", json!({ "rev": 1 })).unwrap();
    assert_eq!((old["page"]["rev"].as_u64(), old["page"]["html"].as_str()), (Some(1), Some("<h1>one</h1>")));
    let exp = |b: &str| b.trim_start_matches("/dl/s/").split('/').next().unwrap().parse::<u64>().unwrap();
    let (e_old, e_cur) = (exp(old["page"]["base"].as_str().unwrap()), exp(cur["page"]["base"].as_str().unwrap()));
    assert!(e_old <= e_cur, "the retired revision's cap ends no later than the current one's ({e_old} <= {e_cur})");
    assert_eq!(rig.call("page_load", json!({ "rev": 9 })).unwrap(), json!({ "page": null, "gone": true }));
    assert!(rig.call("page_load", json!({ "rev": "one" })).is_err());
    assert_eq!(rig.call("page_load", json!({})).unwrap()["page"]["rev"].as_u64(), Some(2), "without rev: the current page, as before");
}

#[test]
fn the_publisher_is_checked_at_the_door_and_a_refusal_writes_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "page-who");
    let Some(rig) = Rig::start(&server, "page-who") else { return };
    let dir = rig.bundle("<p>x</p>");
    let e = rig.call("page_publish", json!({ "dir": dir, "who": "stranger" })).unwrap_err();
    assert!(e.contains("'stranger' is not a managed agent of this project"), "{e}");
    assert!(rig.call("page_publish", json!({ "dir": dir, "who": 7 })).unwrap_err().contains("who: a string"));
    assert!(rig.call("page_publish", json!({ "dir": "work/page", "who": "dev" })).unwrap_err().contains("dir: an absolute folder path"));
    assert!(rig.call("page_publish", json!({ "dir": format!("{}/nowhere", rig.ws.display()), "who": "dev" })).unwrap_err().contains("nothing was published"));
    assert!(!rig.ws.join(".tmm/dashboard/page.json").exists(), "no refusal wrote the store");
    // The person publishes as human (absent `who`).
    assert_eq!(rig.call("page_publish", json!({ "dir": dir })).unwrap()["by"], "human");
    let e = handle_request(&req("page_load", json!({ "session": "no-such-session" })), &crate::server::keys::test_doors()).error.unwrap().message;
    assert!(e.contains("no project for session"), "{e}");
}

#[test]
fn unpublish_makes_no_page_reachable_and_an_unreadable_store_is_not_no_page() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "page-down");
    let Some(rig) = Rig::start(&server, "page-down") else { return };
    let dir = rig.bundle("<p>x</p>");
    assert_eq!(rig.call("page_unpublish", json!({ "who": "dev" })).unwrap()["rev"], Value::Null);
    rig.call("page_publish", json!({ "dir": dir, "who": "dev" })).unwrap();
    assert_eq!(rig.call("page_unpublish", json!({ "who": "dev" })).unwrap()["rev"], 1);
    assert_eq!(rig.dashboard()["page"], Value::Null);
    assert_eq!(rig.call("page_load", json!({})).unwrap()["page"], Value::Null);
    std::fs::write(rig.ws.join(".tmm/dashboard/page.json"), "{broken").unwrap();
    let d = rig.dashboard();
    assert!(d.get("page").is_none(), "an unreadable store never reads as 'no page'");
    assert!(d["page_error"].as_str().unwrap().contains("page.json is not readable"), "{d}");
    assert!(d["asks"].is_array(), "the rest of the dashboard read stands");
}

#[test]
fn the_login_announces_the_page_doors() {
    assert!(super::super::LOGIN_CAPS.contains(&"dashboard_page"));
}

/// S1 (#111 note 11, leader note 12): the page goes through the scope door's
/// ONE wide-root gate. A project whose folder is the home directory gets no
/// page: publish refuses, and a store already there is neither a head nor a
/// load.
#[test]
fn a_project_at_home_gets_no_page() {
    crate::projects::tests::use_test_store();
    let home = dirs::home_dir().unwrap().canonicalize().unwrap();
    assert!(crate::fs::too_wide(&home) && crate::fs::too_wide(std::path::Path::new("/")));
    let session = format!("tmm-page-home-{}", uuid::Uuid::new_v4());
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "page-home");
    let ok = server.run(&["new-session", "-d", "-s", &session, "-n", "keep", "-c", &home.to_string_lossy(), "bash --norc --noprofile"]).is_ok();
    if !ok { eprintln!("no tmux server — skipping"); return; }
    crate::projects::adopt(&session, Some("home-proj")).expect("adopt");
    let project = crate::projects::project_for_session(&session).unwrap().unwrap();
    assert_eq!(std::path::Path::new(&project.path).canonicalize().unwrap(), home, "the project's folder IS home");
    let page = home.join("work-page");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<p>x</p>").unwrap();
    let call = |method: &str, params: Value| {
        let mut params = params;
        params["session"] = json!(session);
        let r = handle_request(&req(method, params), &crate::server::keys::test_doors());
        r.error.map(|e| Err(e.message)).unwrap_or_else(|| Ok(r.result.unwrap_or(Value::Null)))
    };
    let e = call("page_publish", json!({ "dir": page.to_string_lossy() })).unwrap_err();
    assert!(e.contains("too wide") && e.contains("nothing was published"), "{e}");
    assert!(!home.join(".tmm/dashboard").exists(), "nothing written");
    // A store made by hand (or by an older gateway) is still no page.
    crate::projects::page::publish(&home, &page, "human", 1000, &|| 1).unwrap();
    assert_eq!(call("page_load", json!({})).unwrap()["page"], Value::Null);
    let r = handle_hub_request(&req("hub_dashboard", json!({ "session": session })), None);
    assert_eq!(r.result.unwrap()["page"], Value::Null);
    let _ = std::fs::remove_dir_all(home.join(".tmm/dashboard"));
    let _ = std::fs::remove_dir_all(&page);
}

/// Board #252 (ruling 252-1 (3)): the project page's refresh control works only because a load of the CURRENT
/// revision mints a cap that changes with the clock (no deadline: exp = now + the door's lifetime), so a load a
/// second later answers NEW scope URLs for the document and every file it references, which a browser fetches
/// again (measured in the #252 design note: a cached picture under the same URL is not asked for). Both caps open
/// the door.
#[test]
fn two_loads_of_the_current_revision_a_second_apart_answer_different_scope_urls() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "page-rpc-refresh");
    // A witness that cannot observe fails by name, never passes (the reviewer on dfebb159).
    let rig = Rig::start(&server, "page-rpc-refresh").expect("the private tmux server gave no session: this test cannot observe the two loads");
    let dir = rig.bundle("<h1>hello</h1>");
    rig.call("page_publish", json!({ "dir": dir, "who": "dev" })).unwrap();
    let base = |rig: &Rig| rig.call("page_load", json!({})).unwrap()["page"]["base"].as_str().unwrap().to_string();
    let exp = |b: &str| b.trim_start_matches("/dl/s/").split('/').next().unwrap().parse::<u64>().unwrap();
    let first = base(&rig);
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let t0 = now();
    crate::test_wait::until("the clock passed into the next second", std::time::Duration::from_secs(3), || now() > t0);
    let second = base(&rig);
    // Compared, never printed: the two are signed URLs (board #252: no signed URL in a log or an error).
    assert!(first != second, "a load a second later answers another cap");
    assert!(exp(&second) > exp(&first), "its expiry moved with the clock");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    for b in [&first, &second] {
        let css = rt.block_on(get(&format!("{b}style.css")));
        assert!(css.starts_with("HTTP/1.1 200 OK\r\n"), "both caps open the door");
    }
}
