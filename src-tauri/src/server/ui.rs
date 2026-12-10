//! The web UI, served by the gateway on its own port (board #323).
//!
//! ONE source per process (`source()`): the `ui_dir` from config.toml when
//! set, else the `dist/` embedded at build time (feature `embed-ui`), else
//! none. A configured `ui_dir` that has no readable `index.html` is an
//! error the caller sees (`tmm ui` reports it) — never a silent fall back
//! to the embedded copy.
//!
//! Paths: the request target is percent-decoded once; `..`, `.`, an empty
//! segment, a backslash or a NUL refuses (404). A directory source resolves
//! the file with `canonicalize` and must stay under the canonical root, so
//! a symlink cannot reach outside it. The SPA fallback (index.html) answers
//! only NAVIGATIONS — `Accept` names `text/html` and the last segment has no
//! extension — so a missing script or stylesheet is a 404, not a page.
//!
//! index.html gets `<meta name="tmm-gateway" content="1">` injected into the
//! RESPONSE (the bytes on disk / in the binary are untouched): the page uses
//! it to default its connection address to its own origin. It carries no
//! token and no address. Every HTML document the door answers (index.html, the SPA fallback, any other
//! .html of the source) carries a Content-Security-Policy: the apps' policy from tauri.conf.json with the
//! sha256 of each inline script of THAT document added to script-src (board #238, `policy`); assets carry none. index.html and sw.js are `no-cache`; only files Vite named by content
//! hash (`assets/name-<hash>.ext`) are `immutable` — `public/` files keep
//! their own names and revalidate.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tokio::io::{AsyncWrite, AsyncWriteExt};

#[cfg(feature = "embed-ui")]
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/ui_embed.rs"));
}

pub const MARKER: &str = r#"<meta name="tmm-gateway" content="1">"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Dir(PathBuf),
    Embedded,
    None,
}

static CONFIGURED: OnceLock<Option<String>> = OnceLock::new();

/// The gateway's `ui_dir` (call once, before the listener starts).
pub fn configure(ui_dir: Option<String>) {
    let _ = CONFIGURED.set(ui_dir);
}

/// The one source rule.
pub fn source_for(ui_dir: Option<&str>) -> Source {
    match ui_dir {
        Some(d) => Source::Dir(PathBuf::from(d)),
        None if cfg!(feature = "embed-ui") => Source::Embedded,
        None => Source::None,
    }
}

pub fn source() -> Source {
    source_for(CONFIGURED.get().and_then(|d| d.as_deref()))
}

/// Can `src` serve the UI? Ok(kind) or why not — the same resolution the
/// requests use, so `ui_info` never says ok for a directory that 404s.
pub fn check(src: &Source) -> Result<&'static str, String> {
    match src {
        Source::None => Err("this gateway has no web UI: it was built without embed-ui and no ui_dir is set".into()),
        Source::Embedded => lookup_embedded("index.html").map(|_| "embedded").ok_or_else(|| "the embedded UI has no index.html".into()),
        Source::Dir(d) => {
            if !d.is_absolute() {
                return Err(format!("ui_dir {} is not an absolute path", d.display()));
            }
            d.canonicalize().map_err(|e| format!("ui_dir {} cannot be read ({})", d.display(), e.kind()))?;
            // The SAME resolution a request for / takes.
            match resolve(src, "index.html") {
                Found::File(_) => Ok("dir"),
                Found::Refused => Err(format!("ui_dir {}: index.html leaves the directory (a link outside it)", d.display())),
                Found::Missing => Err(format!("ui_dir {} has no readable index.html", d.display())),
            }
        }
    }
}

#[cfg(feature = "embed-ui")]
fn lookup_embedded(rel: &str) -> Option<&'static [u8]> {
    embedded::FILES.binary_search_by(|(k, _)| (*k).cmp(rel)).ok().map(|i| embedded::FILES[i].1)
}
#[cfg(not(feature = "embed-ui"))]
fn lookup_embedded(_rel: &str) -> Option<&'static [u8]> {
    None
}

/// The request target as a relative file path: Ok("") = the root.
pub fn clean_path(target: &str) -> Option<String> {
    let path = target.split(['?', '#']).next().unwrap_or("");
    let path = path.strip_prefix('/')?;
    let decoded = urlencoding::decode(path).ok()?;
    if decoded.contains('\\') || decoded.contains('\0') {
        return None;
    }
    let segs: Vec<&str> = decoded.split('/').collect();
    for (i, s) in segs.iter().enumerate() {
        let last = i + 1 == segs.len();
        if *s == ".." || *s == "." || (s.is_empty() && !last) {
            return None;
        }
    }
    Some(decoded.trim_end_matches('/').to_string())
}

/// One file request against the source — what both `check` and every GET
/// use. `Refused` (a link out of the root, not a regular file) is never
/// mistaken for `Missing`, so it is never answered with the SPA page.
enum Found {
    File(Vec<u8>),
    Missing,
    Refused,
}

fn resolve(src: &Source, rel: &str) -> Found {
    match src {
        Source::None => Found::Missing,
        Source::Embedded => lookup_embedded(rel).map(|b| Found::File(b.to_vec())).unwrap_or(Found::Missing),
        Source::Dir(d) => {
            let Ok(root) = d.canonicalize() else { return Found::Missing };
            let full = match root.join(rel).canonicalize() {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // A dangling link is still a link: refused, not a route.
                    return if std::fs::symlink_metadata(root.join(rel)).is_ok() { Found::Refused } else { Found::Missing };
                }
                Err(_) => return Found::Refused,
            };
            if !full.starts_with(&root) || !full.is_file() {
                return Found::Refused;
            }
            std::fs::read(full).map(Found::File).unwrap_or(Found::Refused)
        }
    }
}

fn is_navigation(rel: &str, accept: &str) -> bool {
    let last = rel.rsplit('/').next().unwrap_or("");
    accept.contains("text/html") && !last.contains('.')
}

pub fn content_type(rel: &str) -> &'static str {
    match Path::new(rel).extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Long cache ONLY for a name Vite gave a content hash (`name-<8 base64url
/// chars>.ext` under assets/). `public/` files copied under their own names
/// (assets/icon.svg, assets/notify.wav, …) change in place across versions,
/// so they revalidate like everything else.
fn cache_control(rel: &str) -> &'static str {
    if is_hashed_asset(rel) { "public, max-age=31536000, immutable" } else { "no-cache" }
}

pub fn is_hashed_asset(rel: &str) -> bool {
    let Some(name) = rel.strip_prefix("assets/") else { return false };
    if name.contains('/') {
        return false;
    }
    // Vite's hash is the LAST 8 characters of the stem, after a '-', and is
    // itself base64url (it may contain '-' or '_': `pdf-D-oSvAqu.js`).
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    let b = stem.as_bytes();
    if b.len() < 10 || b[b.len() - 9] != b'-' {
        return false;
    }
    let hash = &b[b.len() - 8..];
    hash.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
        && hash.iter().any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
}

/// index.html with the hosted marker after `<head>` (or first, when none).
pub fn with_marker(html: &[u8]) -> Vec<u8> {
    let lower = String::from_utf8_lossy(html).to_ascii_lowercase();
    let at = lower.find("<head>").map(|i| i + "<head>".len()).unwrap_or(0);
    let mut out = Vec::with_capacity(html.len() + MARKER.len() + 1);
    out.extend_from_slice(&html[..at]);
    out.extend_from_slice(MARKER.as_bytes());
    out.extend_from_slice(&html[at..]);
    out
}

/// The apps' Content-Security-Policy, the ONE text (tauri.conf.json, read at build time): the served UI
/// is held to what the Tauri apps are (board #238, ruling 238-1 (2)).
fn apps_policy() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json parses");
        conf["app"]["security"]["csp"].as_str().expect("tauri.conf.json has app.security.csp").to_string()
    })
}

/// `'sha256-…'` of every inline `<script>` of `html`, in document order: each element `script` with no `src`
/// attribute and a non-empty text, read by a real HTML parser, the one Tauri's codegen uses for the apps' own
/// hashes (kuchikiki over html5ever: `script:not(:empty)`, its text, CRLF and a lone CR as LF; ruling 238-5).
/// What it guarantees: (1) it never emits a hash for bytes that are not an inline script's text in the document
/// it serves, as the HTML standard's parser reads it (a row compares it with parse5 over every prefix and every
/// one-byte deletion of the vectors and of index.html); (2) for the product's own index.html its hashes are right
/// (rows read the real file independently); (3) what the parser does not read as an inline script gets no hash,
/// so the browser refuses it (fails closed) and its console says so.
fn inline_script_hashes(html: &[u8]) -> Vec<String> {
    use base64::Engine;
    use kuchikiki::traits::*;
    use sha2::{Digest, Sha256};
    let doc = kuchikiki::parse_html().one(String::from_utf8_lossy(html).into_owned()).document_node;
    let Ok(scripts) = doc.select("script:not(:empty)") else { return Vec::new() };
    scripts
        .filter(|s| s.attributes.borrow().get("src").is_none())
        .map(|s| s.as_node().text_contents().replace("\r\n", "\n").replace('\r', "\n"))
        .filter(|text| !text.is_empty())
        .map(|text| format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(Sha256::digest(text.as_bytes()))))
        .collect()
}

/// The policy of a served page: the apps' policy with the hash of each inline script `html` itself
/// holds added to script-src, so a script injected into the page does not run and a changed script in
/// index.html needs no change here.
pub fn policy(html: &[u8]) -> String {
    // The parser returns for every input (a row runs it over every prefix and every one-byte deletion of the
    // vectors and of index.html); should it ever fail on a file's content, the page still gets its answer, with
    // no hash, so its scripts are refused (fails closed) rather than the request dropped.
    let hashes = std::panic::catch_unwind(|| inline_script_hashes(html)).unwrap_or_default();
    let apps = apps_policy();
    if hashes.is_empty() {
        return apps.to_string();
    }
    apps.split(';')
        .map(|d| if d.trim_start().starts_with("script-src ") { format!("{d} {}", hashes.join(" ")) } else { d.to_string() })
        .collect::<Vec<_>>()
        .join(";")
}

/// The response for one static request: (status, content type, cache, Content-Security-Policy, body).
pub fn respond(src: &Source, target: &str, accept: &str) -> (u16, &'static str, &'static str, Option<String>, Vec<u8>) {
    let not_found = |why: &str| (404, "text/plain; charset=utf-8", "no-cache", None, format!("{why}\n").into_bytes());
    if let Err(why) = check(src) {
        return not_found(&why);
    }
    let Some(rel) = clean_path(target) else { return not_found("not found") };
    let rel = if rel.is_empty() { "index.html".to_string() } else { rel };
    let (rel, body) = match resolve(src, &rel) {
        Found::File(b) => (rel, b),
        // Only a route that does not EXIST falls back to the page.
        Found::Missing if is_navigation(&rel, accept) => match resolve(src, "index.html") {
            Found::File(b) => ("index.html".to_string(), b),
            _ => return not_found("not found"),
        },
        Found::Missing | Found::Refused => return not_found("not found"),
    };
    let body = if rel == "index.html" { with_marker(&body) } else { body };
    // Every HTML document the door answers carries the policy, each with its OWN inline scripts' hashes
    // (ruling 238-2 (1)); assets carry none.
    let csp = content_type(&rel).starts_with("text/html").then(|| policy(&body));
    (200, content_type(&rel), cache_control(&rel), csp, body)
}

/// Write the response; HEAD gets the same headers and no body.
pub async fn serve<S: AsyncWrite + Unpin>(stream: S, head: bool, target: &str, accept: &str) {
    serve_from(&source(), stream, head, target, accept).await
}

/// `serve` from a given source: the bytes on the wire, which a row reads (ruling 238-3 (3)).
async fn serve_from<S: AsyncWrite + Unpin>(src: &Source, mut stream: S, head: bool, target: &str, accept: &str) {
    let (status, ctype, cache, csp, body) = respond(src, target, accept);
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let csp = csp.map(|p| format!("Content-Security-Policy: {p}\r\n")).unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\n{csp}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    if !head {
        let _ = stream.write_all(&body).await;
    }
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

/// 400 for a request this port does not speak.
pub async fn bad_request<S: AsyncWrite + Unpin>(mut stream: S) {
    let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
    let _ = stream.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A script-src source for `body`, made here with sha2 and base64 called directly (board #251: no
    /// hash literal in a test; the expectation is the script's text).
    fn sha(body: &str) -> String {
        use base64::Engine;
        use sha2::{Digest, Sha256};
        format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(Sha256::digest(body.as_bytes())))
    }

    fn site(tag: &str) -> PathBuf {
        let d = crate::config::test_scratch(&format!("ui-{tag}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("assets")).unwrap();
        std::fs::write(d.join("index.html"), "<!doctype html><html><head><title>t</title></head></html>").unwrap();
        std::fs::write(d.join("assets/app-BrQ0bpT6.js"), "console.log(1)").unwrap();
        std::fs::write(d.join("sw.js"), "self").unwrap();
        d
    }

    #[test]
    fn paths_are_decoded_once_and_never_leave_the_root() {
        assert_eq!(clean_path("/"), Some("".into()));
        assert_eq!(clean_path("/assets/a.js?v=1"), Some("assets/a.js".into()));
        assert_eq!(clean_path("/a%20b.png"), Some("a b.png".into()));
        for bad in ["/../etc/passwd", "/%2e%2e/etc/passwd", "/assets/../../x", "/a//b", "/a\\b", "/%5c..%5cx", "/a%00b", "/./x", "relative"] {
            assert_eq!(clean_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_directory_source_serves_files_with_types_and_cache_rules() {
        let d = site("serve");
        let src = Source::Dir(d.clone());
        let (s, t, c, _, b) = respond(&src, "/", "text/html");
        assert_eq!((s, t, c), (200, "text/html; charset=utf-8", "no-cache"));
        let html = String::from_utf8(b).unwrap();
        assert!(html.starts_with("<!doctype html><html><head><meta name=\"tmm-gateway\" content=\"1\"><title>"), "{html}");
        assert!(!std::fs::read_to_string(d.join("index.html")).unwrap().contains("tmm-gateway"), "the file on disk is untouched");
        assert_eq!(respond(&src, "/assets/app-BrQ0bpT6.js", "*/*").1, "text/javascript; charset=utf-8");
        assert_eq!(respond(&src, "/assets/app-BrQ0bpT6.js", "*/*").2, "public, max-age=31536000, immutable");
        assert_eq!(respond(&src, "/sw.js", "*/*").2, "no-cache", "the service worker is never cached long");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn only_navigations_fall_back_to_index_and_missing_assets_404() {
        let d = site("spa");
        let src = Source::Dir(d.clone());
        let (s, _, _, _, b) = respond(&src, "/projects/test", "text/html,application/xhtml+xml");
        assert_eq!(s, 200);
        assert!(String::from_utf8(b).unwrap().contains("tmm-gateway"), "a navigation gets the page");
        assert_eq!(respond(&src, "/assets/missing-xyz.js", "*/*").0, 404, "a missing script is not a page");
        assert_eq!(respond(&src, "/assets/missing.css", "text/html").0, 404, "an extension is never a navigation");
        assert_eq!(respond(&src, "/projects/test", "*/*").0, 404, "not a navigation without text/html");
        std::fs::remove_dir_all(&d).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_cannot_reach_outside_the_root() {
        let d = site("link");
        let outside = d.with_extension("secret");
        std::fs::write(&outside, "SECRET").unwrap();
        std::os::unix::fs::symlink(&outside, d.join("leak.txt")).unwrap();
        std::os::unix::fs::symlink("/etc", d.join("etc")).unwrap();
        let src = Source::Dir(d.clone());
        assert_eq!(respond(&src, "/leak.txt", "*/*").0, 404);
        assert_eq!(respond(&src, "/etc/hostname", "*/*").0, 404);
        std::fs::remove_dir_all(&d).ok();
        std::fs::remove_file(&outside).ok();
    }

    #[test]
    fn the_source_rule_and_its_check() {
        assert_eq!(source_for(Some("/x")), Source::Dir("/x".into()));
        assert_eq!(source_for(None), if cfg!(feature = "embed-ui") { Source::Embedded } else { Source::None });
        assert!(check(&Source::None).unwrap_err().contains("no web UI"));
        assert!(check(&Source::Dir("rel/dist".into())).unwrap_err().contains("not an absolute path"));
        assert!(check(&Source::Dir("/nonexistent/dist".into())).unwrap_err().contains("cannot be read"));
        let d = site("check");
        assert_eq!(check(&Source::Dir(d.clone())), Ok("dir"));
        std::fs::remove_file(d.join("index.html")).unwrap();
        assert!(check(&Source::Dir(d.clone())).unwrap_err().contains("no readable index.html"), "a dir without index is not ok");
        assert_eq!(respond(&Source::Dir(d.clone()), "/assets/app-BrQ0bpT6.js", "*/*").0, 404, "and serves nothing");
        std::fs::remove_dir_all(&d).ok();
    }

    /// The apps' policy (tauri.conf.json), read here as text so the row does not use the code's own parse.
    fn apps_policy() -> String {
        let conf = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&conf).unwrap();
        v["app"]["security"]["csp"].as_str().unwrap().to_string()
    }

    #[test]
    fn the_served_page_carries_the_apps_policy_with_the_hash_of_its_own_inline_script() {
        // Board #238 (S8). Each hash is made here from the script's text (`sha`, board #251).
        let d = site("csp");
        std::fs::write(d.join("index.html"), "<!doctype html><html><head><script>window.__a = 1;</script><script type=\"module\" src=\"./assets/app-BrQ0bpT6.js\"></script></head></html>").unwrap();
        let src = Source::Dir(d.clone());
        let (_, _, _, csp, _) = respond(&src, "/", "text/html");
        let csp = csp.expect("index.html carries a policy");
        let apps = apps_policy();
        assert!(apps.contains("script-src 'self' 'wasm-unsafe-eval';"), "the apps allow wasm (S3a): {apps}");
        // ONE text (ruling 238-1 (2)): the served policy is the apps' with the hash in script-src, nothing else.
        assert_eq!(csp, apps.replace("script-src 'self' 'wasm-unsafe-eval';", &format!("script-src 'self' 'wasm-unsafe-eval' {};", sha("window.__a = 1;"))));
        // The SPA fallback is the same page with the same policy; an asset has none.
        assert_eq!(respond(&src, "/projects/x", "text/html").3.as_deref(), Some(csp.as_str()));
        assert_eq!(respond(&src, "/assets/app-BrQ0bpT6.js", "*/*").3, None);
        assert_eq!(respond(&src, "/sw.js", "*/*").3, None);
        assert_eq!(respond(&src, "/missing.js", "*/*").3, None, "a 404 has none");
        // A changed script is allowed with no Rust change: the hash is the served file's.
        std::fs::write(d.join("index.html"), "<html><head><SCRIPT>window.__b = 2;</SCRIPT></head></html>").unwrap();
        let csp = respond(&src, "/", "text/html").3.unwrap();
        assert!(csp.contains(&sha("window.__b = 2;")) && !csp.contains(&sha("window.__a = 1;")), "{csp}");
        // The HTML parser reads CRLF as LF, so the hash is of LF text; no inline script, no hash.
        std::fs::write(d.join("index.html"), "<html><head><script>x\r\ny</script></head></html>").unwrap();
        assert!(respond(&src, "/", "text/html").3.unwrap().contains(&sha("x\ny")));
        std::fs::write(d.join("index.html"), "<html><head><script src=\"a.js\"></script></head></html>").unwrap();
        assert_eq!(respond(&src, "/", "text/html").3.unwrap(), apps);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn both_script_finders_agree_on_the_one_set_of_vectors() {
        // Ruling 238-3 (1): csp-vectors.json, also read by csp.mjs's JS row; its script bodies are parse5's.
        let v: serde_json::Value = serde_json::from_str(include_str!("csp-vectors.json")).unwrap();
        let vectors = v["vectors"].as_array().unwrap();
        assert!(vectors.len() >= 10, "the vectors are read");
        for t in vectors {
            let want: Vec<String> = t["scripts"].as_array().unwrap().iter().map(|b| sha(b.as_str().unwrap())).collect();
            assert_eq!(inline_script_hashes(t["html"].as_str().unwrap().as_bytes()), want, "{}", t["what"]);
        }
    }

    #[test]
    fn the_parser_returns_for_every_input_and_agrees_with_parse5() {
        // Rulings 238-4 (1), 238-5 (c), validator's '<script ' panic (note 23): every byte-prefix and every
        // one-byte deletion of every vector and of the real index.html, read by two real parsers, html5ever (ours)
        // and parse5 (the rig's). Ours must return (a panic fails this row: it is called directly, not through
        // policy's guard), and each hash it gives must be one parse5 gives for the same input (a hash only ours
        // gives is a finding); a hash only parse5 gives is listed and must be a known difference. parse5's answers come from scripts/browser/csp-oracle.mjs,
        // run here by node, which this runner has.
        use base64::Engine;
        let v: serde_json::Value = serde_json::from_str(include_str!("csp-vectors.json")).unwrap();
        let mut docs: Vec<Vec<u8>> = v["vectors"].as_array().unwrap().iter().map(|t| t["html"].as_str().unwrap().as_bytes().to_vec()).collect();
        docs.push(with_marker(&std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../index.html")).unwrap()));
        let mut inputs: Vec<Vec<u8>> = Vec::new();
        for d in &docs {
            for k in 0..=d.len() {
                inputs.push(d[..k].to_vec());
            }
            for k in 0..d.len() {
                inputs.push([&d[..k], &d[k + 1..]].concat());
            }
        }
        let t0 = std::time::Instant::now();
        let ours: Vec<Vec<String>> = inputs.iter().map(|i| inline_script_hashes(i)).collect();
        let finder_ms = t0.elapsed().as_millis();
        let dir = crate::config::test_scratch("ui-oracle");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("docs.json");
        let b64: Vec<String> = inputs.iter().map(|i| base64::engine::general_purpose::STANDARD.encode(i)).collect();
        std::fs::write(&file, serde_json::to_string(&b64).unwrap()).unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let t1 = std::time::Instant::now();
        let out = std::process::Command::new("node").arg(root.join("scripts/browser/csp-oracle.mjs")).arg(&file).current_dir(&root).output().expect("node runs the parse5 oracle");
        assert!(out.status.success(), "the oracle: {}", String::from_utf8_lossy(&out.stderr));
        let theirs: Vec<Vec<String>> = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(theirs.len(), inputs.len());
        let (mut looser, mut stricter) = (Vec::new(), Vec::new());
        for ((input, a), b) in inputs.iter().zip(&ours).zip(&theirs) {
            let mut left = b.clone();
            for h in a {
                match left.iter().position(|x| x == h) {
                    Some(p) => { left.remove(p); }
                    None => looser.push(format!("{h} for {:?}", String::from_utf8_lossy(input))),
                }
            }
            stricter.extend(left.into_iter().map(|h| format!("{h} for {:?}", String::from_utf8_lossy(input))));
        }
        eprintln!("[ui-oracle] {} inputs: html5ever {finder_ms} ms, parse5 {} ms; only parse5: {}", inputs.len(), t1.elapsed().as_millis(), stricter.len());
        for d in stricter.iter().take(20) {
            eprintln!("[ui-oracle] only parse5: {d}");
        }
        assert!(looser.is_empty(), "{} hashes parse5 does not give, first: {:?}", looser.len(), looser.first());
        // Measured: none either way at #238 round 2. A difference that appears later is explained by a vector
        // with its reason before this line is loosened.
        assert!(stricter.is_empty(), "{} hashes only parse5 gives, first: {:?}", stricter.len(), stricter.first());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_real_index_html_is_hashed_as_an_independent_reading_of_it() {
        // The product's own page (ruling 238-2 (1)): its one inline script is a bare `<script>`, so the text
        // between that literal and the next `</script>` is its body, found by plain search, not by the finder.
        let html = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../index.html")).unwrap();
        let mut pages = vec![("index.html", html)];
        if let Some(b) = lookup_embedded("index.html") {
            pages.push(("the embedded index.html", String::from_utf8(b.to_vec()).unwrap()));
        }
        for (name, html) in pages {
            assert_eq!(html.matches("<script>").count(), 1, "{name}: one bare inline script");
            let body = html.split("<script>").nth(1).unwrap().split("</script>").next().unwrap();
            use base64::Engine;
            use sha2::{Digest, Sha256};
            let want = format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(Sha256::digest(body.replace("\r\n", "\n").as_bytes())));
            assert_eq!(inline_script_hashes(&with_marker(html.as_bytes())), vec![want], "{name}");
            // What one answer costs (ruling 238-5 (a)): the parse of this page, measured, printed, not asserted.
            let page = with_marker(html.as_bytes());
            let t = std::time::Instant::now();
            for _ in 0..200 {
                std::hint::black_box(policy(&page));
            }
            eprintln!("[ui-parse] {name}: {} bytes, policy() {} us per answer", page.len(), t.elapsed().as_micros() / 200);
        }
    }

    #[test]
    fn every_html_document_of_the_door_carries_its_own_policy() {
        // Validator's wire controls (#238 note 11): a second HTML page of the UI source, and a script tag
        // whose quoted attribute holds `>` (its hash made from 'var a = 1;' by `sha`).
        let d = site("html");
        std::fs::write(d.join("help.html"), "<html><head><title>h</title><script data-title=\"a > b\">var a = 1;</script></head></html>").unwrap();
        let src = Source::Dir(d.clone());
        let (s, t, _, csp, _) = respond(&src, "/help.html", "text/html");
        assert_eq!((s, t), (200, "text/html; charset=utf-8"));
        assert_eq!(csp.as_deref(), Some(apps_policy().replace("script-src 'self' 'wasm-unsafe-eval';", &format!("script-src 'self' 'wasm-unsafe-eval' {};", sha("var a = 1;"))).as_str()));
        assert_eq!(respond(&src, "/help.html", "*/*").3, csp, "by its type, not by how it was asked");
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn the_policy_is_on_the_bytes_serve_writes() {
        // Ruling 238-3 (3): the answer as it goes on the wire, for GET and HEAD, the page, a second page,
        // the fallback, and an asset (none).
        let d = site("wire");
        std::fs::write(d.join("index.html"), "<html><head><script>window.__a = 1;</script></head></html>").unwrap();
        std::fs::write(d.join("help.html"), "<html><head><script data-title=\"a > b\">var a = 1;</script></head></html>").unwrap();
        let src = Source::Dir(d.clone());
        let wire = |target: &'static str, head: bool| {
            let src = src.clone();
            async move {
                let mut out: Vec<u8> = Vec::new();
                serve_from(&src, &mut out, head, target, "text/html").await;
                let text = String::from_utf8_lossy(&out).into_owned();
                let head_end = text.find("\r\n\r\n").unwrap();
                text[..head_end].lines().find_map(|l| l.strip_prefix("Content-Security-Policy: ").map(str::to_string))
            }
        };
        let page = wire("/", false).await.expect("the page carries the policy on the wire");
        assert!(page.contains(&sha("window.__a = 1;")), "{page}");
        assert_eq!(wire("/", true).await.as_deref(), Some(page.as_str()), "HEAD has the same header");
        assert_eq!(wire("/projects/x", false).await.as_deref(), Some(page.as_str()), "the fallback");
        assert!(wire("/help.html", false).await.unwrap().contains(&sha("var a = 1;")));
        assert_eq!(wire("/assets/app-BrQ0bpT6.js", false).await, None, "an asset has none");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn only_hashed_names_are_cached_for_a_year() {
        for hashed in ["assets/index-BrQ0bpT6.js", "assets/addon-webgl-BrQ0bpT6.js", "assets/_baseUniq-DuDoN5nO.js", "assets/app-D8JWPuoC.css", "assets/pdf-D-oSvAqu.js", "assets/mermaid.core-BOavzzZ-.js", "assets/inter-latin-wght-normal-Dx4kXJAl.woff2"] {
            assert!(is_hashed_asset(hashed), "{hashed}");
        }
        for stable in ["assets/icon.svg", "assets/notify.wav", "assets/kiro.svg", "assets/icon-dark.svg", "assets/open-claw.svg", "sw.js", "index.html", "assets/sub/x-BrQ0bpT6.js"] {
            assert!(!is_hashed_asset(stable), "{stable}");
        }
        // Every file the repo ships under its own name (public/assets) revalidates.
        let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/assets");
        let names: Vec<String> = std::fs::read_dir(&public).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.len() > 3, "public/assets is read");
        for n in &names {
            assert!(!is_hashed_asset(&format!("assets/{n}")), "public/assets/{n} would be cached for a year");
        }
        let d = site("cache");
        std::fs::write(d.join("assets/notify.wav"), "w").unwrap();
        assert_eq!(respond(&Source::Dir(d.clone()), "/assets/notify.wav", "*/*").2, "no-cache");
        std::fs::remove_dir_all(&d).ok();
    }

    #[cfg(unix)]
    #[test]
    fn ui_info_and_get_agree_and_a_refused_link_never_becomes_the_page() {
        // index.html is a link out of the root: check says no, GET / 404s.
        let d = site("agree");
        let outside = d.with_extension("outside.html");
        std::fs::write(&outside, "<html><head></head>OUTSIDE</html>").unwrap();
        std::fs::remove_file(d.join("index.html")).unwrap();
        std::os::unix::fs::symlink(&outside, d.join("index.html")).unwrap();
        let src = Source::Dir(d.clone());
        assert!(check(&src).unwrap_err().contains("leaves the directory"));
        assert_eq!(respond(&src, "/", "text/html").0, 404);
        // index.html is a directory: same answer both ways.
        std::fs::remove_file(d.join("index.html")).unwrap();
        std::fs::create_dir(d.join("index.html")).unwrap();
        assert!(check(&src).is_err());
        assert_eq!(respond(&src, "/", "text/html").0, 404);
        std::fs::remove_dir(d.join("index.html")).unwrap();
        std::fs::write(d.join("index.html"), "<html><head></head></html>").unwrap();
        // An extension-less link out of the root asked as a navigation: 404, not the page.
        std::os::unix::fs::symlink("/etc", d.join("settings")).unwrap();
        std::os::unix::fs::symlink(d.join("gone"), d.join("dangling")).unwrap();
        assert_eq!(respond(&src, "/settings/hostname", "text/html").0, 404);
        assert_eq!(respond(&src, "/settings", "text/html").0, 404, "a link to a dir outside is refused");
        assert_eq!(respond(&src, "/dangling", "text/html").0, 404, "a dangling link is refused");
        assert_eq!(respond(&src, "/real-route", "text/html").0, 200, "a route that does not exist still gets the page");
        std::fs::remove_dir_all(&d).ok();
        std::fs::remove_file(&outside).ok();
    }
}
