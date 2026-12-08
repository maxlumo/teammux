//! Board #207: the server's doors to the settings store. Values go in and never come back out of a list
//! or a refusal.
use super::*;

const KEY: &str = "sk-SENTINEL-207-facade";

fn set(name: &str, value: &str) -> SettingChange {
    SettingChange::Set { name: name.into(), value: value.into() }
}

#[test]
fn a_list_names_every_declared_key_set_or_not_and_never_a_value() {
    let before = list("dsh").unwrap();
    let rev = before["revision"].as_i64().unwrap();
    let after = save("dsh", rev, "deepseek-official (built-in endpoint)", vec![set("DEEPSEEK_API_KEY", KEY)]).unwrap();
    assert_eq!(after["revision"].as_i64().unwrap(), rev + 1);
    assert_eq!(after["names"][0]["name"], "DEEPSEEK_API_KEY");
    assert_eq!(after["names"][0]["set"], true);
    assert!(!after.to_string().contains(KEY), "{after}");
    let removed = save("dsh", rev + 1, "deepseek-official (built-in endpoint)", vec![SettingChange::Remove { name: "DEEPSEEK_API_KEY".into() }]).unwrap();
    assert_eq!(removed["names"][0]["set"], false);
}

#[test]
fn a_refused_write_says_why_without_the_value() {
    for (backend, change, want) in [
        ("claude", set("ANTHROPIC_API_KEY", KEY), "takes no settings"),
        ("dsh", set("DEEPSEEK_API_KEY", "two\nlines"), "one line"),
        ("dsh", set("DEEPSEEK_API_KEY", ""), "empty"),
        ("dsh", set("OPENAI_API_KEY", KEY), "not a setting this backend declares"),
    ] {
        let rev = revision(backend).unwrap_or(0);
        let e = save(backend, rev, crate::backends::Backend::parse(backend).and_then(decl).map(|d| d.destination).unwrap_or(""), vec![change]).unwrap_err();
        assert!(e.contains(want) && !e.contains(KEY), "{backend}: {e}");
    }
    let rev = revision("dsh").unwrap();
    let stale = save("dsh", rev + 7, "deepseek-official (built-in endpoint)", vec![set("DEEPSEEK_API_KEY", KEY)]).unwrap_err();
    assert!(stale.contains("enter the key again") && !stale.contains(KEY), "{stale}");
    assert_eq!(revision("dsh").unwrap(), rev);
}
