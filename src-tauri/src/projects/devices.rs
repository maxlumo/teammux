//! The gateway's devices family, the server's side (board #237): the process-wide store handle that
//! `server::devices` reads and writes through. The family itself is `store::devices`.
//!
//! WHY THIS FAMILY EXPORTS THE HANDLE, NOT OPERATIONS (ruling 250-2 on #250): the Gate's writes are
//! check-then-write under ONE store lock. `Gate::consume` (a pairing's confirmation) runs `may_enrol`,
//! `minter_stands` and `enrol_device` in one closure with the codes map held; `Gate::enrol_by_token`
//! runs `may_enrol` and `enrol_device` the same way. One operation per store method would take the lock
//! once per step and let a revoke of the minting admin, or a key change, land between the check and the
//! write; #237's rulings rest on that atomicity (a revoke is complete; a revoked minter's code admits
//! nobody). So the handle stays, and it is NOT crate-wide in fact: the row below holds its callers at
//! ONE file, `server/devices.rs`.
use super::store::Store;

/// Run `f` against the process-wide store (the facade's one handle).
pub(crate) fn with_store<T>(f: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
    super::with_store(|s| f(s))
}

#[cfg(test)]
mod tests {
    /// Ruling 250-2: the files under src that call this handle, by name, both ways (a new caller and a
    /// lost one each fail here naming the file).
    #[test]
    fn the_devices_store_handle_has_one_caller_the_gate() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_some_and(|x| x == "rs") && std::fs::read_to_string(&p).unwrap().contains(concat!("devices::", "with_store(")) {
                    found.push(p.strip_prefix(&root).unwrap().to_string_lossy().into_owned());
                }
            }
        }
        found.sort();
        assert_eq!(found, ["server/devices.rs"], "the devices family's store handle is the Gate's alone");
    }
}
