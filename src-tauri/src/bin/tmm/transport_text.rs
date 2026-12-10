//! What a failed TCP connect says (board #440), moved out of tmm.rs to make room (board #243).

/// What a failed TCP connect says (board #440). Nothing listening is "not
/// reachable"; a connection the server took and then dropped during the
/// handshake may be the per-IP auth lockout, which refuses before the
/// WebSocket upgrade. It is named as the possible cause, with the real error.
pub(super) fn tcp_connect_failure(server: &str, e: &tokio_tungstenite::tungstenite::Error) -> String {
    use tokio_tungstenite::tungstenite::Error;
    match e {
        Error::Io(io) if matches!(io.kind(), std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound | std::io::ErrorKind::AddrNotAvailable) => {
            format!("server not reachable at {server}: {e}")
        }
        Error::Url(_) => format!("server not reachable at {server}: {e}"),
        _ => format!("{server} refused the connection during the handshake (possibly the per-IP auth lockout, 60 s): {e}"),
    }
}
