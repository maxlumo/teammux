//! One wire payload as one WebSocket message of Noise transport messages (board #236, ruling 236-3
//! (a); plan docs/exec-plans/2026-12-08-per-device-login.md § 4 "The device road").
//!
//! A Noise message is at most 65,535 bytes (Noise rev 34 § 3), a transport message is its plaintext
//! plus a 16-byte tag, and snow 0.10.3 refuses a 65,520-byte plaintext (measured, #236 note 6). So a
//! payload is cut into chunks: each transport PLAINTEXT is one flag byte ([`MORE`] or [`LAST`])
//! followed by at most [`MAX_CHUNK`] payload bytes, and each transport message is written after its
//! 16-bit big-endian length (Noise § 13's recommendation). Every chunk but the last is full; an empty
//! payload is one message holding only [`LAST`]. The flag is inside the authenticated plaintext, so
//! the receiver detects a truncated message; a reordered or altered chunk fails its decryption under
//! the transport's own nonces. Any fault fails the WHOLE message, and the caller closes the session.
//!
//! The transport itself is the caller's (snow's `write_message`/`read_message`, passed in as a
//! closure): no key leaves it and nothing cryptographic is written here.

/// The flag of a chunk that more chunks follow.
pub const MORE: u8 = 0x00;
/// The flag of the message's last chunk.
pub const LAST: u8 = 0x01;
/// The largest Noise message (Noise rev 34 § 3).
pub const NOISE_MAX: usize = 65_535;
/// A transport message's authentication tag.
pub const TAG: usize = 16;
/// Payload bytes per chunk: the largest plaintext (65,519) less the flag byte.
pub const MAX_CHUNK: usize = NOISE_MAX - TAG - 1;

/// Why a message could not be opened. The caller closes the session on any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The message ended before a chunk flagged [`LAST`] (a chunk dropped from its end).
    Truncated,
    /// A length of zero, one past the message's end, or a chunk larger than the limit.
    Length,
    /// The transport refused a chunk (altered, reordered, or under another key).
    Decrypt,
    /// A chunk whose plaintext has no flag, an unknown flag, a [`MORE`] chunk that is not full, or
    /// an empty last chunk after others.
    Flag,
    /// Bytes after the chunk flagged [`LAST`] (an extra chunk).
    Trailing,
}

/// `payload` as one framed message; `write(plaintext, out)` is the transport's next write, which
/// returns the length it wrote into `out` ([`NOISE_MAX`] bytes).
pub fn seal<E>(payload: &[u8], mut write: impl FnMut(&[u8], &mut [u8]) -> Result<usize, E>) -> Result<Vec<u8>, E> {
    let chunks = payload.len().div_ceil(MAX_CHUNK).max(1);
    let mut out = Vec::with_capacity(payload.len() + chunks * (2 + 1 + TAG));
    let mut plain = Vec::with_capacity(MAX_CHUNK + 1);
    let mut buf = vec![0u8; NOISE_MAX];
    for i in 0..chunks {
        let part = &payload[i * MAX_CHUNK..payload.len().min((i + 1) * MAX_CHUNK)];
        plain.clear();
        plain.push(if i + 1 == chunks { LAST } else { MORE });
        plain.extend_from_slice(part);
        let n = write(&plain, &mut buf)?;
        out.extend_from_slice(&(n as u16).to_be_bytes());
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

/// The payload of one framed `message`; `read(ciphertext, out)` is the transport's next read,
/// which returns the plaintext's length in `out` ([`NOISE_MAX`] bytes).
pub fn open<E>(message: &[u8], mut read: impl FnMut(&[u8], &mut [u8]) -> Result<usize, E>) -> Result<Vec<u8>, Fault> {
    let mut out = Vec::with_capacity(message.len());
    let mut buf = vec![0u8; NOISE_MAX];
    let mut at = 0;
    let mut first = true;
    loop {
        if at == message.len() {
            return Err(Fault::Truncated);
        }
        let Some(len) = message.get(at..at + 2) else { return Err(Fault::Length) };
        let len = u16::from_be_bytes([len[0], len[1]]) as usize;
        let Some(chunk) = message.get(at + 2..at + 2 + len).filter(|_| len > TAG) else { return Err(Fault::Length) };
        let n = read(chunk, &mut buf).map_err(|_| Fault::Decrypt)?;
        let (flag, part) = match buf[..n].split_first() {
            Some((f, p)) => (*f, p),
            None => return Err(Fault::Flag),
        };
        if part.len() > MAX_CHUNK {
            return Err(Fault::Length);
        }
        at += 2 + len;
        match flag {
            MORE if part.len() == MAX_CHUNK => out.extend_from_slice(part),
            LAST if first || !part.is_empty() => {
                out.extend_from_slice(part);
                return if at == message.len() { Ok(out) } else { Err(Fault::Trailing) };
            }
            _ => return Err(Fault::Flag),
        }
        first = false;
    }
}
