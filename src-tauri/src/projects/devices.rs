//! The gateway's devices family, the server's side (board #237): the process-wide store handle that
//! `server::devices` reads and writes through. The family itself is `store::devices`.
use super::store::Store;

/// Run `f` against the process-wide store (the facade's one handle).
pub(crate) fn with_store<T>(f: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
    super::with_store(|s| f(s))
}
