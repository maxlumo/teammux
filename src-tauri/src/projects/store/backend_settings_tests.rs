//! Board #207: the settings store's contract, through its public methods.
use super::super::*;
use super::{SaveRefused, SettingChange};

const DECL: &[(&str, &str)] = &[("DEEPSEEK_API_KEY", "deepseek-official https://api.deepseek.com")];
const DEST: &str = "deepseek-official https://api.deepseek.com";

fn set(name: &str, value: &str) -> SettingChange {
    SettingChange::Set { name: name.into(), value: value.into() }
}

#[test]
fn a_save_is_one_revision_and_a_list_names_without_values() {
    let s = Store::open_memory().unwrap();
    assert_eq!(s.backend_settings_revision("dsh").unwrap(), 0, "never set: revision 0");
    assert_eq!(s.backend_settings_save("dsh", DECL, 0, DEST, &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-A")], 100).unwrap(), 1);
    let (rev, rows) = s.backend_settings_list("dsh").unwrap();
    assert_eq!(rev, 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "DEEPSEEK_API_KEY");
    assert_eq!(rows[0].bound_to, DEST);
    assert!(!format!("{rows:?}").contains("SENTINEL"), "a list carries no value");
    // Another backend has its own revision.
    assert_eq!(s.backend_settings_revision("kiro").unwrap(), 0);
    // Replace, then remove: one revision each.
    assert_eq!(s.backend_settings_save("dsh", DECL, 1, DEST, &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-B")], 101).unwrap(), 2);
    assert_eq!(s.backend_settings_for_exec("dsh", 2).unwrap(), vec![("DEEPSEEK_API_KEY".into(), "sk-SENTINEL-B".into(), DEST.into())]);
    assert_eq!(s.backend_settings_save("dsh", DECL, 2, DEST, &[SettingChange::Remove { name: "DEEPSEEK_API_KEY".into() }], 102).unwrap(), 3);
    assert!(s.backend_settings_list("dsh").unwrap().1.is_empty());
    assert!(s.backend_settings_for_exec("dsh", 3).unwrap().is_empty());
}

#[test]
fn a_stale_write_an_undeclared_name_or_another_destination_is_refused_and_nothing_changes() {
    let s = Store::open_memory().unwrap();
    s.backend_settings_save("dsh", DECL, 0, DEST, &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-A")], 100).unwrap();
    // The dialog was opened on revision 0; the store is at 1.
    let stale = s.backend_settings_save("dsh", DECL, 0, DEST, &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-B")], 101).unwrap_err();
    assert_eq!(stale, SaveRefused::Stale { now: 1 });
    assert!(!stale.to_string().contains("SENTINEL"));
    let undeclared = s.backend_settings_save("dsh", DECL, 1, DEST, &[set("OPENAI_API_KEY", "sk-SENTINEL-B")], 101).unwrap_err();
    assert_eq!(undeclared, SaveRefused::Undeclared { name: "OPENAI_API_KEY".into() });
    let elsewhere = s.backend_settings_save("dsh", DECL, 1, "custom https://example.test", &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-B")], 101).unwrap_err();
    assert_eq!(elsewhere, SaveRefused::Destination { name: "DEEPSEEK_API_KEY".into() });
    let twice = s.backend_settings_save("dsh", DECL, 1, DEST, &[set("DEEPSEEK_API_KEY", "x"), set("DEEPSEEK_API_KEY", "y")], 101).unwrap_err();
    assert!(matches!(twice, SaveRefused::Shape(_)));
    assert_eq!(s.backend_settings_revision("dsh").unwrap(), 1, "no refused write bumped the revision");
    assert_eq!(s.backend_settings_for_exec("dsh", 1).unwrap()[0].1, "sk-SENTINEL-A", "the stored value is the first one");
}

#[test]
fn the_launch_reader_refuses_any_revision_but_the_current_one() {
    let s = Store::open_memory().unwrap();
    s.backend_settings_save("dsh", DECL, 0, DEST, &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-A")], 100).unwrap();
    s.backend_settings_save("dsh", DECL, 1, DEST, &[set("DEEPSEEK_API_KEY", "sk-SENTINEL-B")], 101).unwrap();
    let err = s.backend_settings_for_exec("dsh", 1).unwrap_err();
    assert!(err.contains("revision 1, now 2") && err.contains("restart it"), "{err}");
    assert!(!err.contains("SENTINEL"));
}
