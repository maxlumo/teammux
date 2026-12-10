use super::*;
use std::net::Ipv4Addr;

#[test]
fn the_link_is_the_apps_for_every_shared_vector() {
    // Ruling 243-1: link-vectors.json's links were made by the app's buildConnectionLink; a JS row reads it too.
    let v: serde_json::Value = serde_json::from_str(include_str!("link-vectors.json")).unwrap();
    let vectors = v["vectors"].as_array().unwrap();
    assert!(vectors.len() >= 5);
    for t in vectors {
        let (a, tok, s) = (t["address"].as_str().unwrap(), t["token"].as_str().unwrap(), t["socket"].as_str().unwrap());
        assert_eq!(connection_link(a, tok, s).as_deref(), t["link"].as_str(), "{a}");
        assert!(usable(a).is_ok(), "{a} is accepted");
    }
    // Ruling 243-6 (1): what the app refuses (buildConnectionLink null), tmm refuses; and tmm's own two.
    for a in v["refused"].as_array().unwrap() {
        assert!(usable(a.as_str().unwrap()).is_err(), "{a}");
    }
    // Ruling 243-7 (1): what the app takes and tmm refuses (a spelling the parser rewrites, port 0, a query).
    for own in v["tmm_refused"].as_array().unwrap() {
        assert!(usable(own.as_str().unwrap()).is_err(), "{own}");
    }
}

#[test]
fn the_address_rule() {
    let lan = [Ipv4Addr::LOCALHOST, Ipv4Addr::new(192, 168, 1, 5), Ipv4Addr::new(10, 0, 0, 7)];
    // --address wins; a page becomes the app's default address for it (its directory plus `ws`).
    assert_eq!(addresses(Some("https://d1.cloudfront.net/secret/"), "127.0.0.1", 9899, false, &lan).unwrap(), ["wss://d1.cloudfront.net/secret/ws"]);
    assert_eq!(addresses(Some("http://host:9899"), "127.0.0.1", 9899, false, &lan).unwrap(), ["ws://host:9899/ws"]);
    assert_eq!(addresses(Some("wss://mac.tail.ts.net/ws"), "0.0.0.0", 9899, false, &lan).unwrap(), ["wss://mac.tail.ts.net/ws"]);
    assert_eq!(addresses(Some("ws://h:9899/"), "0.0.0.0", 9899, false, &lan).unwrap(), ["ws://h:9899"]);
    // Validator #243 note 21: the browser refuses these hosts, and a derived port 0 is refused like a given one.
    for bad in ["https://256.256.256.256/", "ws://999.1.1.1:1"] {
        assert!(addresses(Some(bad), "0.0.0.0", 9899, false, &lan).is_err(), "{bad}");
    }
    assert!(addresses(None, "192.168.1.5", 0, false, &lan).unwrap_err().contains("port 0"));
    // Ruling 243-7 (1): only the canonical spelling; validator's note 37 spellings refused, the refusal says the form.
    for bad in ["ws:////h:9899", "ws:\\\\h:9899", "ws://@h:9899", "ws://h:9899/token=/ws", "WS://h", "ws://H", "ws://127.1", "wss://h:443/ws", "https://H/", "http://h//"] {
        let e = addresses(Some(bad), "0.0.0.0", 9899, false, &lan).unwrap_err();
        assert!(e.contains("wss://host[:port][/path]"), "{bad}: {e}");
    }
    // A derived address leaves out the default port, as the serialiser writes it.
    assert_eq!(addresses(None, "192.168.1.5", 80, false, &lan).unwrap(), ["ws://192.168.1.5"]);
    assert_eq!(addresses(None, "mac.local", 443, true, &lan).unwrap(), ["wss://mac.local"]);
    assert!(addresses(None, "Mac.Local", 9899, false, &lan).is_err());
    assert!(addresses(None, "0.0.0.0", 0, false, &lan).is_err());
    for bad in ["h:9899", "ftp://h", "ws://", "ws://u:p@h", "ws://h/?token=x", "ws://h/#x", "ws://:9899", "https://h a/", "ws://h:99999", "ws://h:0", "ws://h:9a", "ws://[nothex]:1", "ws://h:70000"] {
        assert!(addresses(Some(bad), "0.0.0.0", 9899, false, &lan).is_err(), "{bad}: {:?}", addresses(Some(bad), "0.0.0.0", 9899, false, &lan));
    }
    // A refusal never repeats the text given (it may be a pasted link with a login in it).
    // Ruling 243-4 (E): a marker in the fragment, the query, the user info and the path of a refused address:
    // none in the refusal.
    for given in ["https://zz9/#?addr=x&token=MARK-F&socket=", "ws://zz9/ws?token=MARK-Q", "ws://MARK-U:pw@zz9/ws", "ftp://zz9/MARK-P/", "ws://zz9:70000/MARK-P2"] {
        let e = addresses(Some(given), "0.0.0.0", 9899, false, &lan).unwrap_err();
        assert!(!e.contains("MARK") && !e.contains("zz9"), "{given}: {e}");
    }
    assert_eq!(addresses(Some("ws://[fd00::5]:9899"), "0.0.0.0", 9899, false, &lan).unwrap(), ["ws://[fd00::5]:9899"]);
    // The config's host: a specific address, TLS → wss; every address → each non-loopback IPv4.
    assert_eq!(addresses(None, "192.168.1.5", 9899, false, &lan).unwrap(), ["ws://192.168.1.5:9899"]);
    assert_eq!(addresses(None, "mac.local", 9900, true, &lan).unwrap(), ["wss://mac.local:9900"]);
    assert_eq!(addresses(None, "fd00::5", 9899, false, &lan).unwrap(), ["ws://[fd00::5]:9899"]);
    assert_eq!(addresses(None, "0.0.0.0", 9899, false, &lan).unwrap(), ["ws://192.168.1.5:9899", "ws://10.0.0.7:9899"]);
    assert_eq!(addresses(None, "::", 9899, true, &lan).unwrap(), ["wss://192.168.1.5:9899", "wss://10.0.0.7:9899"]);
    assert!(addresses(None, "0.0.0.0", 9899, false, &[Ipv4Addr::LOCALHOST]).unwrap_err().contains("--address"));
    // Loopback only (this host behind its proxy): refused, naming --address.
    for lo in ["127.0.0.1", "::1", "localhost"] {
        assert!(addresses(None, lo, 9899, false, &lan).unwrap_err().contains("give --address"), "{lo}");
    }
}

#[test]
fn a_token_is_short_only_when_it_is_neither_the_generated_form_nor_32_characters() {
    // Ruling 243-1 (3): length is all the status can judge; a person's own long token is not warned about.
    for (t, short) in [
        ("a6b0f3c2-1d4e-4f5a-9b8c-7d6e5f4a3b2c", false), // the generated uuid
        ("0123456789abcdef0123456789abcdef", false),     // 32 characters, the person's own
        (&"x".repeat(64), false),
        ("0123456789abcdef0123456789abcde", true), // 31
        ("hunter2", true),
        ("", true),
        ("a6b0f3c2-1d4e-4f5a-9b8c", true), // a cut uuid, 23 characters
    ] {
        assert_eq!(token_is_short(t), short, "{t:?}");
    }
}

#[test]
fn the_qr_renders_every_module_and_decodes_back_to_the_link() {
    // The renderer: two modules per line; reading the half blocks back gives the code's modules and its quiet zone.
    let link = "http://192.168.1.5:9899/#?addr=ws%3A%2F%2F192.168.1.5%3A9899&token=a6b0f3c2-1d4e-4f5a-9b8c-7d6e5f4a3b2c&socket=";
    let lines = qr_lines(link).unwrap();
    let qr = qrcodegen::QrCode::encode_text(link, qrcodegen::QrCodeEcc::Medium).unwrap();
    let (n, q) = (qr.size(), 2);
    let w = (n + 2 * q) as usize;
    assert!(lines.iter().all(|l| l.chars().count() == w));
    let mut dark = vec![vec![false; w]; lines.len() * 2];
    for (r, l) in lines.iter().enumerate() {
        for (c, ch) in l.chars().enumerate() {
            let (top_light, bottom_light) = match ch { '█' => (true, true), '▀' => (true, false), '▄' => (false, true), ' ' => (false, false), o => panic!("{o:?}") };
            dark[2 * r][c] = !top_light;
            dark[2 * r + 1][c] = !bottom_light;
        }
    }
    for y in -q..n + q {
        for x in -q..n + q {
            let inside = (0..n).contains(&x) && (0..n).contains(&y);
            assert_eq!(dark[(y + q) as usize][(x + q) as usize], inside && qr.get_module(x, y), "module ({x},{y})");
        }
    }
    // An independent decoder, the app's own `qr` package (scripts/qr-decode.mjs, run by node in this runner),
    // reads a bitmap of those modules back to the link.
    let scale = 4usize;
    let (pw, ph) = (w * scale, dark.len() * scale);
    let mut rgba = vec![255u8; pw * ph * 4];
    for (y, row) in dark.iter().enumerate() {
        for (x, d) in row.iter().enumerate() {
            if *d {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let i = ((y * scale + dy) * pw + x * scale + dx) * 4;
                        rgba[i..i + 3].fill(0);
                    }
                }
            }
        }
    }
    let dir = crate::config::test_scratch("qr-decode");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("qr.rgba");
    std::fs::write(&file, &rgba).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = std::process::Command::new("node").arg(root.join("scripts/qr-decode.mjs")).arg(&file).arg(pw.to_string()).arg(ph.to_string()).current_dir(&root).output().expect("node runs the decoder");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), link);
    std::fs::remove_dir_all(&dir).ok();
}

/// Ruling 243-7 (1)(d): a GENERATED corpus of address spellings, through tmm's check and link builder on both roads
/// and through the APP's own reader (`parseConnectionLink`, run by node in this runner: scripts/link-oracle.mjs).
/// The property: for EVERY address tmm accepts, the app reads the link tmm made as a usable link with the same
/// address, token and socket. tmm refusing what the app would take is allowed. A disagreement fails by the
/// input's index, never its text.
#[test]
fn every_address_tmm_accepts_is_read_by_the_app_to_the_same_address_token_and_socket() {
    let lan = [Ipv4Addr::LOCALHOST, Ipv4Addr::new(192, 168, 1, 5)];
    let seeds = [
        "ws://192.168.1.5:9899", "wss://mac.tail.ts.net/ws", "wss://d1.cloudfront.net/secret-path/ws", "ws://[fd00::5]:9899",
        "ws://h_x:1", "ws://host.example:65535/a/b/", "https://d1.cloudfront.net/secret/", "http://host:9899", "wss://h",
        "ws://[::1]:9899/ws",
    ];
    // Validator #243 note 37's four, and more of their kind, as fixed cases.
    let fixed = [
        "ws:///h:9899", "ws:////h:9899", "ws:\\\\h:9899", "ws:/\\h:9899", "ws://@h:9899", "ws://:@h:9899", "ws://h:9899/token=/ws",
        "ws://h:9899/%74oken=", "ws://h/;token=", "ws://h/ws/socket=x", "WS://h", "ws://H", "ws://127.1", "ws://0x7f.0.0.1:1",
        "ws://1.2.3", "ws://h.", "ws://h:80", "wss://h:443/ws", "ws://h/./ws", "ws://h/a/../ws", "ws://h//ws", "ws://h/ws%20x",
        "ws://h/é", "ws://é.example", "ws://xn--9ca.example", "ws://[::ffff:1.2.3.4]", "ws://[FD00::5]", "ws://h:09899",
        "https:///h/", "https://@h/", "http://h:9899/?", "http://h:9899/#", "ws://h?", "ws://h#", "ws://h/ws?",
    ];
    let inserts = ["/", "\\", "@", ":", ":@", "%", "%41", "=", "&", "#", "?", " ", "\t", ".", "..", "A", "é", "\u{200b}", "token=", "socket=", "?token=x", "#token=x", "[", "]", "0", "~", "_", "-", "'", "\""];
    let mut inputs: Vec<String> = seeds.iter().chain(fixed.iter()).map(|s| s.to_string()).collect();
    for s in seeds {
        let at: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
        for &i in &at {
            for ins in inserts {
                inputs.push(format!("{}{ins}{}", &s[..i], &s[i..]));
            }
        }
        for (k, &i) in at.iter().enumerate().take(at.len() - 1) {
            let j = at[k + 1];
            inputs.push(format!("{}{}", &s[..i], &s[j..])); // a character deleted
            inputs.push(format!("{}{}{}", &s[..j], &s[i..j], &s[j..])); // a character doubled
            inputs.push(format!("{}{}{}", &s[..i], s[i..j].to_ascii_uppercase(), &s[j..])); // a character's case
        }
    }
    // The derived road: config.toml's host and port.
    let hosts = ["192.168.1.5", "mac.local", "Mac.Local", "h_x", "1.2.3", "127.1", "fd00::5", "FD00::5", "::ffff:1.2.3.4", "h.", "h a", "h/x", "h@x", "h:1", "é.example", "", "0x7f.0.0.1", "0.0.0.0", "::"];
    let mut derived = Vec::new();
    for h in hosts {
        for port in [0u16, 1, 80, 443, 9899, 65535] {
            for tls in [false, true] {
                derived.push((h, port, tls));
            }
        }
    }
    let token = "tok en+&=/?#~*%";
    let socket = "/tmp/tmux-501/de fault&=";
    // (index, address tmm printed, link tmm printed) for every input tmm accepts.
    let mut accepted: Vec<(usize, String, String)> = Vec::new();
    let mut refused = 0;
    let given = inputs.iter().map(|g| addresses(Some(g), "0.0.0.0", 9899, false, &lan));
    let from_config = derived.iter().map(|&(h, p, t)| addresses(None, h, p, t, &lan));
    for (i, r) in given.chain(from_config).enumerate() {
        match r {
            Ok(found) => {
                for a in found {
                    let l = connection_link(&a, token, socket).unwrap_or_else(|| panic!("input {i}: accepted, and no link made"));
                    accepted.push((i, a, l));
                }
            }
            Err(_) => refused += 1,
        }
    }
    let dir = crate::config::test_scratch("link-oracle");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("links.json");
    std::fs::write(&file, serde_json::to_string(&accepted.iter().map(|(_, _, l)| l).collect::<Vec<_>>()).unwrap()).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = std::process::Command::new("node").arg(root.join("scripts/link-oracle.mjs")).arg(&file).current_dir(&root).output().expect("node runs the app's reader");
    assert!(out.status.success(), "the oracle: {}", String::from_utf8_lossy(&out.stderr));
    let read: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(read.len(), accepted.len());
    let differ: Vec<usize> = accepted.iter().zip(&read).filter(|((_, a, _), r)| !(r["kind"] == "link" && r["address"] == a.as_str() && r["token"] == token && r["socket"] == socket)).map(|((i, _, _), _)| *i).collect();
    eprintln!("[link-oracle] {} inputs ({} given, {} derived): {} links accepted and read by the app, {refused} refused; differing: {}", inputs.len() + derived.len(), inputs.len(), derived.len(), accepted.len(), differ.len());
    std::fs::remove_dir_all(&dir).ok();
    assert!(differ.is_empty(), "the app reads these inputs' links differently (indices): {differ:?}");
    // The corpus reaches both sides of the check: canonical addresses are accepted on both roads.
    assert!(accepted.len() >= 20 && refused > 1000, "accepted {}, refused {refused}", accepted.len());
}

/// Board #237: the pairing link is the same page and address with `pair` and `sk` in place of
/// `token`, through the one builder (the token link's own vectors pin the page and the address).
#[test]
fn the_pairing_link_carries_pair_and_sk_where_the_token_link_carries_the_token() {
    let a = "ws://192.168.1.5:9899";
    let token = connection_link(a, "T", "s").unwrap();
    let pair = pairing_link(a, "c-_0", "k_-1", "s").unwrap();
    assert_eq!(pair, token.replace("&token=T&", "&pair=c-_0&sk=k_-1&"));
    assert_eq!(pair, "http://192.168.1.5:9899/#?addr=ws%3A%2F%2F192.168.1.5%3A9899&pair=c-_0&sk=k_-1&socket=s");
}

/// Board #250: tmm reads the pairing link `pairing_link` writes (values made at run time); each part
/// that is missing, doubled or does not decode is refused by name, and no refusal repeats the text.
#[test]
fn tmm_reads_back_the_pairing_link_and_refuses_each_bad_part_by_name() {
    use base64::Engine;
    use rand::RngCore;
    let e = |b: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
    let (mut code, mut sk) = ([0u8; 24], [0u8; 32]);
    rand::thread_rng().fill_bytes(&mut code);
    rand::thread_rng().fill_bytes(&mut sk);
    for a in ["ws://192.168.1.5:9899", "wss://gw.example/tmm/ws", "ws://[fd00::5]:9899"] {
        let link = pairing_link(a, &e(&code), &e(&sk), "/tmp/s").unwrap();
        let got = read_pairing_link(&link).unwrap_or_else(|_| panic!("{a}: the pairing link was refused (the refusal is withheld)"));
        assert!((got.address.as_str(), got.code, got.gateway_public) == (a, code, sk), "{a}: the link does not read back to its address, code and gateway key (the code is not shown)");
    }
    let good = pairing_link("ws://192.168.1.5:9899", &e(&code), &e(&sk), "s").unwrap();
    let token_link = connection_link("ws://192.168.1.5:9899", "T", "s").unwrap();
    let cases = [
        (good.replace("#?", "#"), "no #? part"),
        (token_link, "has no 'pair'"),
        (good.replace(&format!("&sk={}", e(&sk)), ""), "has no 'sk'"),
        (good.replace(&format!("pair={}", e(&code)), &format!("pair={}", e(&code[..23]))), "'pair' is not a pairing code"),
        (good.replace(&format!("sk={}", e(&sk)), "sk=*"), "'sk' is not base64url"),
        (format!("{good}&sk={}", e(&sk)), "'sk' more than once"),
        (good.replace("addr=ws%3A%2F%2F192.168.1.5%3A9899", "addr=ws%3A%2F%2FGW.example%3A9899"), "the link's address"),
    ];
    for (link, words) in cases {
        let Err(why) = read_pairing_link(&link) else { panic!("{words}: refused") };
        assert!(why.contains(words), "{words}: the refusal does not name that part (the refusal is withheld)");
        assert!(!why.contains(&e(&code)) && !why.contains(&e(&code[..23])), "a refusal never repeats the code");
    }
}
