/// File system operations for remote file browsing
use serde::Serialize;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

mod motion;
pub mod find;
pub use motion::{motion_photo, Motion};
pub(crate) use motion::motion_in;
#[cfg(test)]
pub(crate) use motion::tests::fixture as motion_fixture;

const MAX_READ_SIZE: u64 = 50 * 1024 * 1024; // 50MB
const MAX_PREVIEW_SIZE: u64 = 512 * 1024; // 512KB for text preview

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub file_type: String, // "file", "dir", "broken" (target type for navigation; "broken" = dangling symlink)
    pub size: u64,
    pub modified: u64, // unix timestamp
    pub permissions: String,
    pub hidden: bool,
    /// True if this entry is a symbolic link (regardless of target type).
    /// `file_type` reflects the *target* type so navigation Just Works
    /// (clicking a symlink-to-dir behaves like a dir); `is_symlink` lets the
    /// UI render an overlay/badge to distinguish links from regular entries.
    #[serde(default)]
    pub is_symlink: bool,
    /// For symlinks: the raw target path (`readlink`). Empty otherwise.
    /// Useful for tooltips and broken-link diagnostics.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link_target: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileStat {
    pub path: String,
    pub name: String,
    #[serde(rename = "type")]
    pub file_type: String,
    pub size: u64,
    pub modified: u64,
    pub permissions: String,
    pub readable: bool,
    pub writable: bool,
    pub is_text: bool,
    pub mime_hint: String,
    #[serde(default)]
    pub is_symlink: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link_target: String,
    /// A Motion Photo's embedded video (board #133, `fs/motion.rs`): measured here, in the
    /// stat of ONE file, never per entry of `list_dir`. Absent for every other file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
}

/// THE wide-root gate (board #433; the project page's cap, #111; the path search, #144): `/`
/// and the canonical home directory are never a scope to share or to search. `p` is canonical.
pub fn too_wide(p: &Path) -> bool {
    let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok());
    p == Path::new("/") || home.as_deref() == Some(p)
}

pub fn resolve(p: &str) -> String {
    resolve_path(p).to_string_lossy().to_string()
}

/// Expand `~` to the user's home directory but do NOT canonicalize.
///
/// `list_dir` and `stat_file` use this so the path the user navigated to is
/// preserved verbatim through the response — clicking a symlinked folder
/// keeps you under the symlink path instead of jumping to the canonical
/// target. (`fs::read_dir` and `fs::metadata` follow symlinks at the
/// filesystem layer, so the contents/stat still reflect the real target.)
pub(crate) fn expand_path(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix('~') {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest.trim_start_matches('/'));
        }
    }
    PathBuf::from(p)
}

fn resolve_path(p: &str) -> PathBuf {
    let expanded = expand_path(p);
    // Canonicalize if exists, otherwise return as-is.
    // Used by read/write/delete/rename/upload/download where canonicalization
    // is harmless and helps normalize `..` traversal.
    expanded.canonicalize().unwrap_or(expanded)
}

fn format_permissions(mode: u32) -> String {
    let mut s = String::with_capacity(10);
    let types = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (bit, ch) in types {
        s.push(if mode & bit != 0 { ch } else { '-' });
    }
    s
}

pub(crate) fn mime_hint(name: &str) -> String {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "xml" | "html" | "htm" => "text/html",
        "js" | "mjs" | "cjs" => "text/javascript",
        "ts" | "tsx" => "text/typescript",
        "rs" => "text/rust",
        "py" => "text/python",
        "rb" => "text/ruby",
        "go" => "text/go",
        "java" => "text/java",
        "c" | "h" => "text/c",
        "cpp" | "cc" | "cxx" | "hpp" => "text/cpp",
        "css" | "scss" | "less" => "text/css",
        "sh" | "bash" | "zsh" | "fish" => "text/shell",
        "sql" => "text/sql",
        "svelte" => "text/svelte",
        "vue" => "text/vue",
        "txt" | "log" | "env" | "gitignore" | "dockerignore" => "text/plain",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "zip" | "tar" | "gz" | "bz2" | "xz" | "7z" => "application/archive",
        other => streamed_media_type(other).unwrap_or("application/octet-stream"),
    }
    .to_string()
}

/// The ONE lookup for what a browser's own `<video>` / `<audio>` plays from a
/// streamed `/dl` URL (board #182 video, #416 audio): `mime_hint` (what Files
/// calls it) and `server::download::media_content_type` (what `/dl` serves it
/// as, and what may carry a stream signature) both read these rows, so they
/// cannot drift apart. `ext` is lower-case, without the dot. Everything else is
/// `None`: documents and executables never get a media type off `/dl`.
pub(crate) fn streamed_media_type(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        // m4a is AAC in an MP4 container; a bare .aac is ADTS, its own type (review #416).
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "weba" => "audio/webm",
        _ => return None,
    })
}

fn is_text_file(path: &Path, name: &str) -> bool {
    let mime = mime_hint(name);
    if mime.starts_with("text/")
        || mime == "application/json"
        || mime == "application/toml"
        || mime == "application/yaml"
    {
        return true;
    }
    // Check first 512 bytes for binary content
    if let Ok(mut f) = std::fs::File::open(path) {
        use std::io::Read;
        let mut buf = [0u8; 512];
        if let Ok(n) = f.read(&mut buf) {
            return !buf[..n].contains(&0);
        }
    }
    false
}

pub fn get_cwd(session: &str) -> Result<String, String> {
    // No session (Files opened standalone, before any terminal pane) → start in
    // the user's home directory. A live session that fails to report a path
    // (e.g. it was just killed) falls back the same way rather than erroring.
    if session.trim().is_empty() {
        return Ok(crate::tmux::home_dir());
    }
    Ok(crate::tmux::pane_cwd(session).unwrap_or_else(|_| crate::tmux::home_dir()))
}

pub fn list_dir(path: &str, show_hidden: bool) -> Result<Vec<FileEntry>, String> {
    // Use expand_path (no canonicalize) so navigating into a symlinked
    // directory keeps the symlink path in the address bar.
    // `fs::read_dir` follows symlinks transparently at the OS level, so the
    // contents listed are still the target's contents.
    let dir = expand_path(path);
    let entries =
        fs::read_dir(&dir).map_err(|e| format!("Cannot read {}: {}", dir.display(), e))?;

    let mut result: Vec<FileEntry> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let hidden = name.starts_with('.');
        if !show_hidden && hidden {
            continue;
        }

        // `entry.file_type()` does NOT traverse symlinks (uses dirent/lstat),
        // so it returns Ok even for broken links — that's how we display
        // dangling symlinks instead of silently dropping them.
        let raw_ft = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let is_symlink = raw_ft.is_symlink();
        let entry_path = entry.path();

        let (file_type, size, modified, mode, link_target) = if is_symlink {
            // Read the link target for display ("readlink" semantics).
            let link_target = fs::read_link(&entry_path)
                .ok()
                .map(|t| t.to_string_lossy().to_string())
                .unwrap_or_default();

            // Try to follow the link to determine target type for navigation
            // and to surface the target's size/mtime (more useful than the
            // link's own metadata for the file list).
            match fs::metadata(&entry_path) {
                Ok(target_meta) => {
                    let kind = if target_meta.is_dir() { "dir" } else { "file" };
                    let m = target_meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    (
                        kind,
                        target_meta.len(),
                        m,
                        target_meta.permissions().mode(),
                        link_target,
                    )
                }
                Err(_) => {
                    // Dangling symlink — fall back to the link's own metadata
                    // (lstat). Marked "broken" so the UI can highlight it.
                    let sm = fs::symlink_metadata(&entry_path).ok();
                    let m = sm
                        .as_ref()
                        .and_then(|s| s.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let mo = sm.as_ref().map(|s| s.permissions().mode()).unwrap_or(0);
                    let sz = sm.as_ref().map(|s| s.len()).unwrap_or(0);
                    ("broken", sz, m, mo, link_target)
                }
            }
        } else {
            // Regular file or directory.
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let kind = if meta.is_dir() { "dir" } else { "file" };
            let m = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (
                kind,
                meta.len(),
                m,
                meta.permissions().mode(),
                String::new(),
            )
        };

        result.push(FileEntry {
            path: entry_path.to_string_lossy().to_string(),
            name,
            file_type: file_type.to_string(),
            size,
            modified,
            permissions: format_permissions(mode),
            hidden,
            is_symlink,
            link_target,
        });
    }

    // Sort: dirs first, then alphabetical (case-insensitive).
    // "broken" symlinks sort with files (after dirs).
    result.sort_by(|a, b| {
        let dir_ord = (a.file_type != "dir").cmp(&(b.file_type != "dir"));
        dir_ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(result)
}

pub fn stat_file(path: &str) -> Result<FileStat, String> {
    // Don't canonicalize: keep the path the caller asked for so symlink
    // navigation paths stay stable through the response.
    let p = expand_path(path);
    // First check if it's a symlink (lstat). If yes, capture target for
    // diagnostics and try to follow for the actual stat. Broken symlinks
    // are surfaced with the link's own metadata + "broken" file_type.
    let link_meta = fs::symlink_metadata(&p)
        .map_err(|e| format!("stat error: {} — {}", e, p.display()))?;
    let is_symlink = link_meta.file_type().is_symlink();
    let link_target = if is_symlink {
        fs::read_link(&p)
            .ok()
            .map(|t| t.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let (meta, broken) = match fs::metadata(&p) {
        Ok(m) => (m, false),
        Err(_) if is_symlink => (link_meta.clone(), true),
        Err(e) => return Err(format!("stat error: {} — {}", e, p.display())),
    };

    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let file_type = if broken {
        "broken"
    } else if meta.is_dir() {
        "dir"
    } else {
        "file"
    };
    let mode = meta.permissions().mode();
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let is_text = if !broken && meta.is_file() {
        is_text_file(&p, &name)
    } else {
        false
    };

    Ok(FileStat {
        path: p.to_string_lossy().to_string(),
        name,
        file_type: file_type.to_string(),
        size: meta.len(),
        modified,
        permissions: format_permissions(mode),
        readable: mode & 0o400 != 0,
        writable: mode & 0o200 != 0,
        is_text,
        mime_hint: mime_hint(&p.to_string_lossy()),
        is_symlink,
        link_target,
        motion: if !broken && meta.is_file() { motion_photo(&p.to_string_lossy()) } else { None },
    })
}

pub fn read_file(path: &str) -> Result<String, String> {
    read_file_with_revision(path).map(|(content, _)| content)
}

/// `read_file` plus the revision of the bytes it decoded (board #434): the
/// sha256 hex of exactly those bytes, so a review anchors to what was shown.
pub fn read_file_with_revision(path: &str) -> Result<(String, String), String> {
    let p = resolve_path(path);
    let meta = fs::metadata(&p).map_err(|e| format!("read error: {}", e))?;
    if meta.len() > MAX_PREVIEW_SIZE {
        return Err(format!(
            "File too large for preview: {} bytes (max {})",
            meta.len(),
            MAX_PREVIEW_SIZE
        ));
    }
    let bytes = fs::read(&p).map_err(|e| format!("read error: {}", e))?;
    use sha2::{Digest, Sha256};
    let revision = hex::encode(Sha256::digest(&bytes));
    let content = String::from_utf8(bytes).map_err(|e| format!("read error: stream did not contain valid UTF-8 ({e})"))?;
    Ok((content, revision))
}

pub fn write_file(path: &str, content: &str) -> Result<(), String> {
    let p = resolve_path(path);
    fs::write(&p, content).map_err(|e| format!("write error: {}", e))
}

pub fn create_dir(path: &str) -> Result<(), String> {
    let p = resolve_path(path);
    fs::create_dir_all(&p).map_err(|e| format!("mkdir error: {}", e))
}

pub fn delete_path(path: &str) -> Result<(), String> {
    let p = resolve_path(path);
    if p.is_dir() {
        fs::remove_dir_all(&p).map_err(|e| format!("delete error: {}", e))
    } else {
        fs::remove_file(&p).map_err(|e| format!("delete error: {}", e))
    }
}

pub fn rename_path(from: &str, to: &str) -> Result<(), String> {
    let f = resolve_path(from);
    let t = resolve_path(to);
    fs::rename(&f, &t).map_err(|e| format!("rename error: {}", e))
}

pub fn download_file(path: &str) -> Result<(String, String), String> {
    let p = resolve_path(path);
    let meta = fs::metadata(&p).map_err(|e| format!("download error: {}", e))?;
    if meta.len() > MAX_READ_SIZE {
        return Err(format!(
            "File too large: {} bytes (max {})",
            meta.len(),
            MAX_READ_SIZE
        ));
    }
    let bytes = fs::read(&p).map_err(|e| format!("download error: {}", e))?;
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok((name, b64))
}

/// The raw length of one piece of a file read on the socket (board #265, ruling 265-4): base64 makes it 128,000 bytes,
/// what the lowest supported link (25 KiB/s) moves in 5 s, so a small answer behind it waits within the client's 6 s;
/// far inside the 1 MiB bound on any one outbound frame (`server::frame_bound::FRAME_BOUND`). The app's PIECE.
pub const PIECE_MAX: u64 = 96_000;

/// One version of a file, from its metadata: a hash (sha256, the first 16 bytes in hex) of its device and inode, its
/// size, its modification time and its status-change time, both in nanoseconds (rulings 265-3, 265-4: a hash, so the
/// door's ETag does not publish the inode). Size and mtime alone are NOT an identity (validator, #265
/// note 30: a same-size replacement that kept the mtime was stitched into a file matching neither): a replace by rename
/// is a new inode, and any write moves the ctime, which no caller can set back. The download door's ETag is this,
/// quoted (board #305's validator, the same hole closed for its range requests).
pub fn version_tag(meta: &fs::Metadata) -> String {
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let ctime = (meta.ctime() as i128) * 1_000_000_000 + meta.ctime_nsec() as i128;
        digest16(&format!("{:x}-{:x}-{:x}-{:x}-{:x}", meta.dev(), meta.ino(), meta.len(), mtime.as_nanos(), ctime))
    }
    #[cfg(not(unix))]
    {
        digest16(&format!("{:x}-{:x}", meta.len(), mtime.as_nanos()))
    }
}

fn digest16(s: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(&Sha256::digest(s.as_bytes())[..16])
}

fn version_of(meta: &fs::Metadata) -> String {
    version_tag(meta)
}

/// One piece of a file for the socket (board #265): at most `PIECE_MAX` bytes from `offset`, as base64, with the
/// file's size and version. `revision` (the version the first piece answered) must still be the file's, before AND
/// after the bytes are read: a file that changed between pieces, or while one was read, is refused by name, never
/// stitched. A longer request is refused by name.
pub struct Piece { pub name: String, pub data: String, pub offset: u64, pub size: u64, pub revision: String }
pub fn read_piece(path: &str, offset: u64, length: u64, revision: Option<&str>) -> Result<Piece, String> {
    use std::io::{Read, Seek, SeekFrom};
    if length == 0 || length > PIECE_MAX {
        return Err(format!("a piece is 1 to {PIECE_MAX} bytes, not {length}"));
    }
    let p = resolve_path(path);
    let mut file = fs::File::open(&p).map_err(|e| format!("download error: {}", e))?;
    let before = file.metadata().map_err(|e| format!("download error: {}", e))?;
    if !before.is_file() {
        return Err("download error: not a file".into());
    }
    let now = version_of(&before);
    if revision.is_some_and(|r| r != now) {
        return Err("the file changed while it was read".into());
    }
    let size = before.len();
    // The ceiling the whole-file read had (MAX_READ_SIZE): a preview or a fallback never holds a larger file whole.
    if size > MAX_READ_SIZE {
        return Err(format!("File too large: {size} bytes (max {MAX_READ_SIZE})"));
    }
    if offset > size {
        return Err(format!("offset {offset} is past the file's end ({size} bytes)"));
    }
    let want = length.min(size - offset) as usize;
    let mut bytes = vec![0u8; want];
    file.seek(SeekFrom::Start(offset)).map_err(|e| format!("download error: {}", e))?;
    file.read_exact(&mut bytes).map_err(|e| format!("download error: {}", e))?;
    let after = fs::metadata(&p).map_err(|e| format!("download error: {}", e))?;
    if version_of(&after) != now {
        return Err("the file changed while it was read".into());
    }
    use base64::Engine;
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Ok(Piece { name, data: base64::engine::general_purpose::STANDARD.encode(&bytes), offset, size, revision: now })
}

/// Where an upload to `path` lands: THE one validator for the one upload
/// door, the HTTP channel's `fs_upload_begin` (board #23; the base64
/// `fs_upload` RPC was removed by board #25). It is
/// `resolve_path`'s rule (`~` expanded, canonical) applied to the PARENT, so
/// `..` resolves for a file that does not exist yet, and it refuses up front
/// what a write would only fail on later: an empty, relative or NUL-carrying
/// path, a name that is `.`/`..`/absent, a missing parent, a directory.
pub(crate) fn upload_target(path: &str) -> Result<PathBuf, String> {
    if path.is_empty() { return Err("upload path is empty".into()); }
    if path.contains('\0') { return Err("upload path contains NUL".into()); }
    let expanded = expand_path(path);
    if !expanded.is_absolute() { return Err(format!("upload path must be absolute: {path}")); }
    let name = match expanded.file_name() {
        Some(n) if !path.ends_with("/..") && !path.ends_with("/.") => n.to_os_string(),
        _ => return Err(format!("upload path has no file name: {path}")),
    };
    let parent = expanded.parent().ok_or_else(|| format!("upload path has no file name: {path}"))?;
    let dir = parent.canonicalize().map_err(|_| format!("no such directory: {}", parent.display()))?;
    if !dir.is_dir() { return Err(format!("not a directory: {}", dir.display())); }
    // An existing target resolves whole, as `resolve_path` always did: an
    // upload onto a symlink replaces the file it points to, not the link.
    let target = dir.join(name);
    let target = target.canonicalize().unwrap_or(target);
    if target.is_dir() { return Err(format!("a directory is in the way: {}", target.display())); }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::mime_hint;

    #[test]
    fn video_extensions_are_video_so_files_streams_them() {
        // Board #182: the rows match server::download::media_content_type.
        assert_eq!(mime_hint("demo.MP4"), "video/mp4");
        assert_eq!(mime_hint("/a/b/clip.m4v"), "video/mp4");
        assert_eq!(mime_hint("screen.webm"), "video/webm");
        assert_eq!(mime_hint("take.mov"), "video/quicktime");
        assert_eq!(mime_hint("rip.mkv"), "video/x-matroska");
        // Board #416: audio, one row per extension, the same as media_content_type.
        for (name, mime) in [
            ("song.mp3", "audio/mpeg"), ("MEMO.M4A", "audio/mp4"), ("voice.aac", "audio/aac"),
            ("take.ogg", "audio/ogg"), ("/a/take.oga", "audio/ogg"), ("clip.opus", "audio/ogg"),
            ("beep.wav", "audio/wav"), ("lossless.flac", "audio/flac"), ("clip.weba", "audio/webm"),
        ] {
            assert_eq!(mime_hint(name), mime, "{name}");
        }
        assert_eq!(mime_hint("notes.md"), "text/markdown");
        assert_eq!(mime_hint("blob.bin"), "application/octet-stream");
    }
}

#[cfg(test)]
mod upload_target_tests {
    use super::upload_target;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = crate::config::test_scratch(&format!("ut-{tag}"));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        d.canonicalize().unwrap()
    }

    #[test]
    fn a_new_file_in_an_existing_directory_is_its_canonical_path() {
        let d = scratch("new");
        let got = upload_target(&format!("{}/sub/../a.bin", d.display())).unwrap();
        assert_eq!(got, d.join("a.bin"), "`..` is resolved through the parent, the file need not exist");
    }

    #[test]
    fn an_existing_file_is_its_own_target() {
        let d = scratch("old");
        std::fs::write(d.join("x"), b"1").unwrap();
        assert_eq!(upload_target(&format!("{}/x", d.display())).unwrap(), d.join("x"));
    }

    #[test]
    fn an_existing_symlink_resolves_to_the_file_it_points_to() {
        let d = scratch("link");
        std::fs::write(d.join("real"), b"1").unwrap();
        std::os::unix::fs::symlink(d.join("real"), d.join("sub/link")).unwrap();
        assert_eq!(upload_target(&format!("{}/sub/link", d.display())).unwrap(), d.join("real"));
    }

    #[test]
    fn what_cannot_be_written_as_a_file_is_refused_by_name() {
        let d = scratch("bad");
        for (path, why) in [
            (String::new(), "empty"),
            ("relative/a".to_string(), "absolute"),
            (format!("{}/sub/a\0b", d.display()), "NUL"),
            (format!("{}/missing/a", d.display()), "directory"),
            (format!("{}/sub", d.display()), "directory"),
            (format!("{}/sub/..", d.display()), "name"),
            ("/".to_string(), "name"),
        ] {
            let e = upload_target(&path).expect_err(&path);
            assert!(e.contains(why), "{path:?}: {e}");
        }
    }
}
