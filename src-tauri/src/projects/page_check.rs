//! The author's check of a page bundle (board #213): what the reader will get, said before publishing.
//! Pure: it reads index.html's text and asks two questions of the caller, whether a path the page names
//! is a file the page can reach and whether the door serves its type. page.rs runs it on every publish
//! (a refusal names each picture that cannot show; a warning never stops the publish) and on its own
//! for `tmm dashboard publish --check`. A line scanner, not a parser: it reads the pictures a page names
//! by `src`, `srcset` or `poster` on `<img>`, `<source>`, `<video>` and `<input>`, and CSS `url()` in a
//! `<style>` or a `style` attribute; what a script would build, or a name split by an entity, is not
//! something it sees (no script runs in the frame anyway).

/// One finding. None stops a publish (ruling 213-3: a scanner that is not the browser's parser is
/// sometimes wrong, and a reader already sees a lost picture as a marked place); `lost` says the reader
/// will not get that picture, the others are style warnings. `--check` exits 1 on any finding.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Finding {
    pub lost: bool,
    pub what: String,
    pub fix: String,
}

/// Where a picture reference lands.
#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
    /// A file the page's door serves (in the bundle, or a project file through `../../../`), with the
    /// validated, decoded last segment the check opened: its type is judged from that name, never from
    /// the raw URL text (ruling 213-4 (a): `logo%2Epng` is `logo.png`).
    File(String),
    /// Nothing there.
    Missing,
    /// Out of the bundle and not under the project root.
    Outside,
    /// A segment the page's door refuses (an encoded `/`, `\\` or NUL, an empty one): board #213 round 1.
    Refused,
}

/// Where a reference sits, which decides the types it may have (ruling 213-2 (2)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// `<img src|srcset>`, `<source srcset>`, `<video poster>`, `<input type=image src>`: an image.
    Picture,
    /// A CSS `url()`: a picture, a font or another stylesheet.
    Css,
}

/// The pictures a page names, in document order (deduplicated), and its style text.
fn refs(html: &str) -> (Vec<(String, Place)>, String) {
    // Ruling 213-3: an HTML comment is not part of the page; it is blanked before the scan (same length,
    // so every offset still matches).
    let html = &blank_comments(html);
    let lower = html.to_ascii_lowercase();
    let mut out: Vec<(String, Place)> = Vec::new();
    let mut css = String::new();
    let mut push = |v: &str, place: Place| {
        let v = (v.trim().to_string(), place);
        if !v.0.is_empty() && !out.contains(&v) {
            out.push(v);
        }
    };
    let mut at = 0;
    while let Some(i) = lower[at..].find('<').map(|i| i + at) {
        let end = match lower[i..].find('>') { Some(e) => i + e, None => break };
        let tag = &html[i + 1..end];
        let ltag = &lower[i + 1..end];
        let name: String = ltag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if name == "style" {
            let close = lower[end..].find("</style").map(|c| end + c).unwrap_or(lower.len());
            css.push_str(&html[end + 1..close.max(end + 1)]);
            css.push('\n');
            at = close.max(end + 1);
            continue;
        }
        for (attr, value) in attrs(tag) {
            // Ruling 213-3: an attribute value is what the browser reads after its character references.
            let value = decode_entities(&value);
            match (name.as_str(), attr.as_str()) {
                ("img" | "input", "src") | ("video", "poster") => push(&value, Place::Picture),
                ("img" | "source", "srcset") => {
                    for u in srcset_urls(&value) {
                        push(&u, Place::Picture);
                    }
                }
                // A style attribute reads as a rule of its own element, so html's and body's count as theirs.
                (_, "style") => {
                    css.push_str(&format!("\n{name}{{{value}}}\n"));
                }
                _ => {}
            }
        }
        at = end + 1;
    }
    for u in css_urls(&css) {
        push(&u, Place::Css);
    }
    (out, css)
}

/// `<!-- … -->` replaced by spaces of the same byte length (an unclosed one runs to the end).
fn blank_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        let end = rest[i + 4..].find("-->").map(|e| i + 4 + e + 3).unwrap_or(rest.len());
        out.extend(std::iter::repeat_n(' ', end - i));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The character references a file name may hold: the five XML ones, `&nbsp;`, and numeric ones.
fn decode_entities(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut rest = v;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let name = &after[..e];
            let c = match name {
                "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some('\u{a0}'),
                n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
                n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            c.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => { out.push(c); rest = &after[e + 1..]; }
            None => { out.push('&'); rest = after; }
        }
    }
    out.push_str(rest);
    out
}

/// A srcset's URLs by the HTML URL-token rule: a URL runs to whitespace (so a `data:` URL keeps its
/// commas); a trailing comma ends the candidate; otherwise its descriptors run to the next comma.
fn srcset_urls(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = v;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if rest.is_empty() { break; }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let url = &rest[..end];
        if let Some(u) = url.strip_suffix(',') {
            out.push(u.trim_end_matches(',').to_string());
            rest = &rest[end..];
            continue;
        }
        out.push(url.to_string());
        rest = &rest[end..];
        rest = rest.find(',').map(|c| &rest[c + 1..]).unwrap_or("");
    }
    out
}

/// A tag's attributes (name lowercased), quoted or bare.
fn attrs(tag: &str) -> Vec<(String, String)> {
    let b = tag.as_bytes();
    let mut i = b.iter().position(|c| c.is_ascii_whitespace()).unwrap_or(b.len());
    let mut out = Vec::new();
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') { i += 1; }
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' { i += 1; }
        let name = tag[s..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let v = i + 1;
                i = v;
                while i < b.len() && b[i] != q { i += 1; }
                value = tag[v..i.min(b.len())].to_string();
                i += 1;
            } else {
                let v = i;
                while i < b.len() && !b[i].is_ascii_whitespace() { i += 1; }
                value = tag[v..i].to_string();
            }
        }
        if !name.is_empty() {
            out.push((name, value));
        }
    }
    out
}

/// Every `url(...)` in a style text.
fn css_urls(css: &str) -> Vec<String> {
    let lower = css.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("url(").map(|i| i + at) {
        let close = match css[i + 4..].find(')') { Some(c) => i + 4 + c, None => break };
        out.push(css[i + 4..close].trim().trim_matches(['"', '\'']).to_string());
        at = close + 1;
    }
    out
}

/// The declarations of rules whose selector names `html`, `body` or `:root`.
fn root_decls(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selector = rest[..open].rsplit(['}', ';']).next().unwrap_or("").to_ascii_lowercase();
        let close = rest[open..].find('}').map(|c| open + c).unwrap_or(rest.len());
        let names_root = selector.split(',').any(|s| {
            let s = s.trim();
            s == "html" || s == "body" || s == ":root" || s.starts_with("html ") || s.starts_with("body ") || s.starts_with(":root ")
        });
        if names_root {
            out.extend(rest[open + 1..close].split(';').map(|d| d.trim().to_string()).filter(|d| !d.is_empty()));
        }
        rest = &rest[(close + 1).min(rest.len())..];
    }
    out
}

/// The check. `reach` resolves a relative reference (as written, before any query or fragment) against
/// the bundle; `served` is the door's own content type for a file name, or None when it serves none.
pub fn check(html: &str, reach: &dyn Fn(&str) -> Reach, served: &dyn Fn(&str) -> Option<&'static str>) -> Vec<Finding> {
    let (pictures, css) = refs(html);
    let mut out = Vec::new();
    for (p, place) in pictures {
        let lower = p.to_ascii_lowercase();
        if lower.starts_with("data:") || lower.starts_with('#') {
            continue;
        }
        if lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("//") {
            out.push(Finding { lost: true, what: format!("{p}: a picture from another site; the page's policy loads pictures from its own files only"), fix: "copy the picture into the page's folder and name it by its relative path".into() });
            continue;
        }
        if lower.contains(':') && !lower.contains('/') && !lower.contains('.') {
            continue;
        }
        if p.starts_with('/') {
            out.push(Finding { lost: true, what: format!("{p}: an absolute path does not reach the page's files"), fix: "name it relative to index.html (a project file is ../../../<path from the project root>)".into() });
            continue;
        }
        let path = p.split(['?', '#']).next().unwrap_or("");
        match reach(path) {
            Reach::Missing => out.push(Finding { lost: true, what: format!("{path}: no such file in the page's folder"), fix: "add the file or correct the name (names are case-sensitive)".into() }),
            Reach::Outside => out.push(Finding { lost: true, what: format!("{path}: outside the page's folder and the project"), fix: "keep pictures in the page's folder, or name a project file as ../../../<path from the project root>".into() }),
            Reach::Refused => out.push(Finding { lost: true, what: format!("{path}: a name the page's door refuses (an encoded /, \\ or NUL, or an empty segment)"), fix: "name the file by plain path segments".into() }),
            Reach::File(leaf) => {
                let file = leaf.as_str();
                let ext = || file.rsplit('.').next().filter(|e| *e != file).map(|e| format!(".{e}")).unwrap_or_else(|| "nameless".into());
                match (served(file), place) {
                    (None, _) => out.push(Finding { lost: true, what: format!("{path}: a {} file is not served to a page", ext()), fix: "use png, jpg, gif, webp, svg, avif, bmp or ico".into() }),
                    // Ruling 213-2 (2): a picture's place takes an image, by the door's own content type.
                    (Some(t), Place::Picture) if !t.starts_with("image/") => out.push(Finding { lost: true, what: format!("{path}: a {} file ({t}) where the page shows a picture", ext()), fix: "name an image here: png, jpg, gif, webp, svg, avif, bmp or ico".into() }),
                    _ => {}
                }
            }
        }
    }
    // The meta is read in the same comment-free text as every reference (ruling 213-4 (b)).
    let lower_html = blank_comments(html).to_ascii_lowercase();
    let meta = lower_html.contains("name=\"color-scheme\"") || lower_html.contains("name='color-scheme'") || lower_html.contains("name=color-scheme");
    if meta || css.to_ascii_lowercase().contains("color-scheme") {
        out.push(Finding { lost: false, what: "the page sets color-scheme: the app's theme decides it, so it has no effect (an !important one can still fight the theme)".into(), fix: "remove color-scheme; style with the app's tokens (var(--text), var(--bg), …)".into() });
    }
    for d in root_decls(&css) {
        let Some((prop, value)) = d.split_once(':') else { continue };
        let prop = prop.trim().to_ascii_lowercase();
        let value = value.trim().to_ascii_lowercase();
        let colour = matches!(prop.as_str(), "color" | "background" | "background-color");
        if colour && !value.starts_with("var(") && value != "inherit" && value != "transparent" && value != "none" && !value.is_empty() {
            out.push(Finding { lost: false, what: format!("{prop}: {value} on html, body or :root: a literal colour stays the same in the light and the dark theme"), fix: format!("use a token instead, e.g. {prop}: var(--{})", if prop == "color" { "text" } else { "bg" }) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(html: &str) -> Vec<Finding> {
        let reach = |p: &str| match p {
            "a.png" | "sub/b.svg" | "c.tiff" | "../../../docs/x.png" | "noext" | "style.css" | "f.woff2" => Reach::File(p.rsplit('/').next().unwrap().into()),
            // The opened leaf is the decoded one, as page.rs's reach returns it.
            "a%2Epng" => Reach::File("a.png".into()),
            "bad%2Fname.png" => Reach::Refused,
            p if p.starts_with("../") && !p.starts_with("../../../") => Reach::Outside,
            _ => Reach::Missing,
        };
        let served = |f: &str| match f.rsplit('.').next() { Some("png") => Some("image/png"), Some("svg") => Some("image/svg+xml"), Some("jpg") => Some("image/jpeg"), Some("css") => Some("text/css"), Some("woff2") => Some("font/woff2"), _ => None };
        check(html, &reach, &served)
    }
    fn whats(f: &[Finding]) -> Vec<(bool, String)> {
        f.iter().map(|f| (f.lost, f.what.split(':').next().unwrap_or("").to_string())).collect()
    }

    #[test]
    fn a_picture_the_reader_will_get_passes_and_each_that_will_not_is_refused_by_name() {
        let html = r#"<html><head><style>.hero{background:url('sub/b.svg')}</style></head><body>
<img src="a.png"><IMG SRC=sub/b.svg><img src="logo2/gone.png" alt=x><img src="c.tiff"><img src="https://x.example/p.png">
<img src="/abs.png"><img srcset="a.png 1x, missing2.png 2x"><video poster="../../../docs/x.png"></video>
<img src="../up.png"><img src="noext"><img src="data:image/png;base64,AAAA"><div style="background-image: url(gone3.png)"></div>
<img src="a.png?v=2#frag"></body></html>"#;
        assert_eq!(whats(&run(html)), [
            (true, "logo2/gone.png".to_string()), (true, "c.tiff".into()), (true, "https".into()), (true, "/abs.png".into()),
            (true, "missing2.png".into()), (true, "../up.png".into()), (true, "noext".into()), (true, "gone3.png".into()),
        ]);
        let f = run(html);
        assert!(f[1].what.contains("a .tiff file is not served"), "{}", f[1].what);
        assert!(f[6].what.contains("a nameless file"), "{}", f[6].what);
        assert!(f.iter().all(|f| !f.fix.is_empty()), "every finding says its fix");
    }

    #[test]
    fn a_colour_scheme_or_a_literal_root_colour_is_a_warning_and_tokens_are_not() {
        let scheme = run(r#"<html><head><style>:root { color-scheme: light dark; } body { font-family: serif; color: #222; background: var(--bg) } p { color: red }</style></head><body></body></html>"#);
        assert_eq!(whats(&scheme), [(false, "the page sets color-scheme".to_string()), (false, "color".into())]);
        assert!(scheme[1].what.starts_with("color: #222 on html, body or :root"), "{}", scheme[1].what);
        assert_eq!(whats(&run(r#"<meta name="color-scheme" content="light dark"><body style="background-color: white">"#)), [(false, "the page sets color-scheme".to_string()), (false, "background-color".into())]);
        assert!(run("<style>html{color:var(--text);background:transparent}</style><p style=\"color:red\">x</p>").is_empty(), "tokens and a paragraph's own colour pass");
    }

    #[test]
    fn a_picture_place_takes_an_image_and_a_refused_name_is_named() {
        // Ruling 213-2 (2): an existing stylesheet or font where a picture goes is refused; in CSS it is fine.
        let f = run(r#"<img src="style.css"><img srcset="f.woff2 2x"><style>@font-face{src:url(f.woff2)} @import url(style.css);</style><img src="bad%2Fname.png">"#);
        assert_eq!(whats(&f), [(true, "style.css".to_string()), (true, "f.woff2".into()), (true, "bad%2Fname.png".into())]);
        assert!(f[0].what.contains("(text/css) where the page shows a picture"), "{}", f[0].what);
        assert!(f[2].what.contains("a name the page's door refuses"), "{}", f[2].what);
    }

    #[test]
    fn validator_2s_false_findings_are_none_now_comments_entities_and_a_data_srcset() {
        // Ruling 213-3, validator-2's fixtures on 9511d876: each was a false 'cannot show'.
        assert!(run(r#"<!-- <img src="unused.png"> --><img src="a.png">"#).is_empty(), "a commented-out picture is not the page's");
        assert!(run(r#"<img src="a&#46;png"><img src="sub/b&#x2E;svg"><img src="a.png?x=1&amp;y=2">"#).is_empty(), "character references are decoded first");
        assert!(run("<img srcset=\"data:image/svg+xml,%3Csvg%20xmlns=%27http://www.w3.org/2000/svg%27%20width=%272%27%20height=%272%27/%3E 1x, a.png 2x\">").is_empty(), "a data: URL keeps its commas; a.png is the second candidate");
        // The HTML rule, as the browser reads it: "c.png,d.png" with no space is ONE URL; "e.png," ends its candidate.
        assert_eq!(srcset_urls("a.png 1x,b.png 2x, c.png,d.png 3x, e.png, f.png"), ["a.png", "b.png", "c.png,d.png", "e.png", "f.png"]);
        assert_eq!(whats(&run(r#"<img srcset="data:x,y 1x, gone.png 2x">"#)), [(true, "gone.png".to_string())]);
    }

    #[test]
    fn the_type_is_the_opened_leafs() {
        // Ruling 213-4 (a): `a%2Epng` opens `a.png`, an image.
        assert_eq!(run(r#"<img src="a%2Epng">"#), Vec::new());
    }

    #[test]
    fn a_commented_out_colour_scheme_meta_is_no_finding() {        // Ruling 213-4 (b): the meta is read with comments blanked, like every reference.
        assert_eq!(run(r#"<!-- <meta name="color-scheme" content="light dark"> --><img src="a.png">"#), Vec::new());
        assert_eq!(run(r#"<meta name="color-scheme" content="light dark">"#).len(), 1, "a live meta still warns");
    }
}
