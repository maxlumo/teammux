//! Board #236 (ruling 236-11): every Dockerfile that builds src-tauri from a COPY of the tree (not
//! the whole checkout) copies every PATH dependency of src-tauri/Cargo.toml too. The incident: #236
//! added `crates/noise-frame` as a path dependency, docker/validator/Dockerfile copied src-tauri
//! only, and the e2e/live image no longer built (validator-2, measured). The manifest is read with
//! a TOML parser (toml_edit, the crate's own), every dependency table included.
//!
//! WHAT IT DOES NOT READ (named limit, measured by validator-2 on #236): only each COPY's SOURCE.
//! A COPY of the crate into another stage, or to a destination where cargo does not find it, passes
//! this row; building the image is the check for that.
//!
//! Why a Rust row and not a pnpm test row: no TOML parser is among the JS dependencies, and adding
//! one changes pnpm-lock.yaml (the network road the leader runs); this crate already has toml_edit.
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// The repository-relative directories of every `path` dependency in `manifest` (src-tauri's).
fn path_deps(manifest: &str) -> Vec<String> {
    let doc: toml_edit::DocumentMut = manifest.parse().expect("src-tauri/Cargo.toml parses");
    let mut tables: Vec<&dyn toml_edit::TableLike> = Vec::new();
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(t) = doc.get(key).and_then(|i| i.as_table_like()) { tables.push(t); }
    }
    if let Some(targets) = doc.get("target").and_then(|i| i.as_table_like()) {
        for (_, t) in targets.iter() {
            for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
                if let Some(d) = t.get(key).and_then(|i| i.as_table_like()) { tables.push(d); }
            }
        }
    }
    let mut out = Vec::new();
    for t in tables {
        for (_, dep) in t.iter() {
            if let Some(p) = dep.as_table_like().and_then(|d| d.get("path")).and_then(|p| p.as_str()) {
                let rel = Path::new("src-tauri").join(p);
                // Normalise "src-tauri/../crates/x" to "crates/x".
                let mut parts: Vec<String> = Vec::new();
                for c in rel.components() {
                    match c { std::path::Component::ParentDir => { parts.pop(); } std::path::Component::Normal(n) => parts.push(n.to_string_lossy().into()), _ => {} }
                }
                out.push(parts.join("/"));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// What a Dockerfile that copies src-tauri does not copy of `deps`.
fn missing(dockerfile: &str, deps: &[String]) -> Vec<String> {
    let copies: Vec<&str> = dockerfile.lines().filter_map(|l| l.trim().strip_prefix("COPY ")).filter_map(|l| l.split_whitespace().next()).collect();
    if !copies.iter().any(|c| c.trim_end_matches('/') == "src-tauri") { return Vec::new(); }
    deps.iter().filter(|d| !copies.iter().any(|c| { let c = c.trim_end_matches('/'); c == "." || **d == c || d.starts_with(&format!("{c}/")) })).cloned().collect()
}

#[test]
fn every_dockerfile_that_copies_src_tauri_copies_its_path_dependencies() {
    let deps = path_deps(&std::fs::read_to_string(repo().join("src-tauri/Cargo.toml")).unwrap());
    assert!(deps.contains(&"crates/noise-frame".to_string()), "the row reads the manifest: {deps:?}");
    let mut stack = vec![repo().join("docker")];
    let mut seen = 0;
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !(name == "Dockerfile" || name.ends_with(".Dockerfile")) { continue; }
            let text = std::fs::read_to_string(&p).unwrap();
            if text.lines().any(|l| l.trim().starts_with("COPY src-tauri")) { seen += 1; }
            assert_eq!(missing(&text, &deps), Vec::<String>::new(), "{} copies src-tauri but not every path dependency", p.display());
        }
    }
    assert!(seen >= 1, "docker/validator/Dockerfile is among them");
    // The control: the same file without the copy fails by name.
    let validator = std::fs::read_to_string(repo().join("docker/validator/Dockerfile")).unwrap();
    let without: String = validator.lines().filter(|l| !l.contains("COPY crates/noise-frame")).map(|l| format!("{l}\n")).collect();
    assert_eq!(missing(&without, &deps), ["crates/noise-frame"]);
}
