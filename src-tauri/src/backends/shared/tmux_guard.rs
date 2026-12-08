//! The tmux guard first on a managed agent's PATH (board #209, incident #192).
//!
//! Every agent on a host runs in ONE tmux server. On 2026-12-03 an agent's own
//! `TMUX_TMPDIR=$d tmux kill-server`, typed in its pane, ended that server: in a
//! pane `$TMUX` names the real server and tmux follows it, so `TMUX_TMPDIR`
//! isolated nothing. The guard is a small `sh` script named `tmux` in
//! `<config>/tmux-guard/`, put FIRST on the launch recipe's PATH, so a managed
//! agent's `tmux …` reaches it before the real binary. It refuses two slips and
//! `exec`s the real tmux for everything else (exit code, output, signals and the
//! terminal stay tmux's own):
//!
//! * (a) a kill-server (any argument that is `kill-server` or a prefix tmux
//!   accepts for it, `kill-ser` and longer, alone or as a `;`-separated piece,
//!   wherever it stands) with no `-S`/`-L`, or whose `-S`/`-L` names a
//!   PROTECTED server: `$TMUX`'s, or the gateway's own (baked at render), compared
//!   by file identity (`-ef`, links followed), a link that leads nowhere refused, and
//!   a `-L` label that is a protected socket's file name refused (ruling 209-5);
//! * (b) any call with `TMUX_TMPDIR` set and no `-S`/`-L` while `$TMUX` names a
//!   server that does not live in `<TMUX_TMPDIR>/tmux-<uid>/`: the caller believes
//!   it is isolated and is not. Inside that directory TMUX still picks the server,
//!   whatever its label; that is the caller's own place (ruling 209-3).
//!
//! kill-session and kill-window pass: they end one thing, tmm itself and a person
//! use them, and #192's chain was kill-server. The guard stops a slip by PATH
//! only: an absolute path (`/usr/bin/tmux`), `command -p`, a reset PATH, a
//! `source-file`/`-f` file or `run-shell` that holds kill-server, an alias or a
//! function are not stopped. A target literally named `kill-server` is refused
//! too (the accepted false positive). agents-overview.md § The tmux guard.

use std::path::{Path, PathBuf};

/// The directory the guard lives in, put first on every recipe PATH.
pub(crate) fn dir() -> PathBuf {
    crate::config::config_dir().join("tmux-guard")
}

/// The socket of the server the gateway itself drives: its configured socket,
/// else where a bare tmux from this process goes (`tmux::implicit_socket`).
fn gateway_socket() -> String {
    crate::tmux::get_socket().unwrap_or_else(|| crate::tmux::implicit_socket().to_string_lossy().into_owned())
}

/// The real tmux, found on this process's PATH with the guard's own directory
/// left out, so the guard never names itself. `None`: the guard walks PATH at
/// call time instead.
fn real_tmux(guard_dir: &Path) -> Option<PathBuf> {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let own = canon(guard_dir);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).filter(|d| canon(d) != own).collect();
    let joined = std::env::join_paths(dirs).unwrap_or_default();
    if let Ok(Some(p)) = crate::tmux::find_on_path("tmux", &joined) {
        return Some(p);
    }
    let fallback = PathBuf::from(crate::tmux::find_tmux());
    (fallback.is_absolute() && fallback.parent().map(canon) != Some(own)).then_some(fallback)
}

/// The guard's text: `real` the tmux it execs (empty = walk PATH at call time),
/// `guard_dir` its own canonical directory (skipped by that walk), `gateway` the
/// gateway's server socket, `uid` for `-L` (tmux's `<TMUX_TMPDIR>/tmux-<uid>/<label>`).
pub(crate) fn script(real: &str, guard_dir: &str, gateway: &str, uid: u32) -> String {
    let q = crate::shell::quote_always;
    format!(
        r#"#!/bin/sh
# TeamMux tmux guard (board #209, incident #192). Written by TeamMux; rewritten when it differs.
# Refuses (a) kill-server with no -S/-L or on a protected server (compared by file identity),
# (b) a call with TMUX_TMPDIR set and no -S/-L while TMUX names a server outside that directory. Everything else execs the real tmux.
# It stops a slip by PATH only: an absolute path, command -p, run-shell, source-file, an alias
# or a function reach tmux unguarded.
real={real}
guard_dir={guard_dir}
gateway={gateway}
uid={uid}
refuse() {{ printf 'tmux guard: %s\n' "$1" >&2; exit 1; }}
canon() {{
  case "$1" in */*) cd_=${{1%/*}}; b_=${{1##*/}} ;; *) cd_=.; b_=$1 ;; esac
  [ -n "$cd_" ] || cd_=/
  if d_=$(cd -- "$cd_" 2>/dev/null && pwd -P); then printf '%s/%s\n' "${{d_%/}}" "$b_"; else printf '%s\n' "$1"; fi
}}
sock=; label=; named=; want=; opts=1; kill=
for a do
  case ";$a;" in *";kill-ser;"*|*";kill-serv;"*|*";kill-serve;"*|*";kill-server;"*) kill=1 ;; esac
  if [ -n "$want" ]; then
    case $want in S) sock=$a; named=1 ;; L) label=$a; named=1 ;; esac
    want=; continue
  fi
  [ -n "$opts" ] || continue
  case $a in
    --) opts= ;;
    -?*)
      rest=${{a#-}}
      while [ -n "$rest" ]; do
        c=${{rest%"${{rest#?}}"}}; rest=${{rest#?}}
        case $c in
          [cfLST])
            if [ -n "$rest" ]; then
              case $c in S) sock=$rest; named=1 ;; L) label=$rest; named=1 ;; esac
            else want=$c; fi
            break ;;
        esac
      done ;;
    *) opts= ;;
  esac
done
case "${{TMUX:-}}" in ""|,*) here= ;; *) here=${{TMUX%%,*}} ;; esac
if [ -n "$kill" ]; then
  [ -n "$named" ] || refuse "refused kill-server with no -S or -L: it would end the tmux server every agent and session here runs on (${{here:-$gateway}}). Name a server you created yourself: tmux -S <socket you created> kill-server"
  if [ -n "$sock" ]; then target=$sock; else
    # tmux resolves -L under a TMUX_TMPDIR that exists, else under its default directory
    # (ruling 209-5, measured): so a label that is a protected socket's file name is refused
    # whatever TMUX_TMPDIR says.
    label=${{label:-default}}
    for p in "$here" "$gateway"; do
      [ -n "$p" ] && [ "$label" = "${{p##*/}}" ] && refuse "refused kill-server -L $label: $label is the name of the shared tmux server's socket, and where -L lands depends on TMUX_TMPDIR. Name a server you created yourself: tmux -S <socket you created> kill-server"
    done
    target=${{TMUX_TMPDIR:-/tmp}}/tmux-$uid/$label
  fi
  # The same server is the same FILE (device and inode, `-ef`, which follows every link, the
  # last one included), or the same resolved spelling when it does not exist yet. A target
  # whose identity cannot be read (a link that leads nowhere, a shell without -ef) is refused.
  [ / -ef / ] 2>/dev/null || refuse "refused kill-server: this shell cannot compare files, so it cannot tell $target from the shared server. Use a tmux -S <socket you created> from a shell that can"
  [ -h "$target" ] && [ ! -e "$target" ] && refuse "refused kill-server on $target: it is a link whose target cannot be read, so it may be the shared server. Name the socket itself: tmux -S <socket you created> kill-server"
  t=$(canon "$target")
  for p in "$here" "$gateway"; do
    [ -n "$p" ] || continue
    if [ "$target" -ef "$p" ] || [ "$t" = "$(canon "$p")" ]; then
      refuse "refused kill-server on $target: that is the shared tmux server every agent and session here runs on. Name a server you created yourself: tmux -S <socket you created> kill-server"
    fi
  done
fi
if [ -z "$named" ] && [ -n "${{TMUX_TMPDIR:-}}" ] && [ -n "$here" ]; then
  # The promise (ruling 209-3): refused when TMUX names a server that does not live in the
  # directory TMUX_TMPDIR names. Inside it TMUX still picks the server, whatever its label.
  want_dir=$(cd -- "$TMUX_TMPDIR" 2>/dev/null && pwd -P)/tmux-$uid
  have=$(canon "$here")
  [ "${{have%/*}}" = "$want_dir" ] || refuse "refused: TMUX_TMPDIR=$TMUX_TMPDIR isolates nothing here: in a pane TMUX wins over TMUX_TMPDIR, so this call would reach $here. Use tmux -S <socket you created> ..., or unset TMUX first (env -u TMUX)"
fi
if [ -z "$real" ] || [ ! -x "$real" ] || [ -d "$real" ]; then
  real=; ifs_=$IFS; IFS=:; set -f
  for d in $PATH; do
    [ -n "$d" ] || d=.
    [ -x "$d/tmux" ] && [ ! -d "$d/tmux" ] || continue
    [ "$(cd -- "$d" 2>/dev/null && pwd -P)" = "$guard_dir" ] && continue
    real=$d/tmux; break
  done
  IFS=$ifs_; set +f
  [ -n "$real" ] || {{ printf 'tmux guard: no tmux found on PATH\n' >&2; exit 127; }}
fi
exec "$real" "$@"
"#,
        real = q(real),
        guard_dir = q(guard_dir),
        gateway = q(gateway),
        uid = uid,
    )
}

/// Write the guard into `guard_dir` when its text differs (or it is not 0700),
/// atomically: a concurrent call sees the old file or the new one, never half.
pub(crate) fn ensure_in(guard_dir: &Path, gateway: &str) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(guard_dir).map_err(|e| format!("{}: {e}", guard_dir.display()))?;
    let own = std::fs::canonicalize(guard_dir).map_err(|e| format!("{}: {e}", guard_dir.display()))?;
    let real = real_tmux(&own).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    // SAFETY: getuid has no preconditions and cannot fail.
    let text = script(&real, &own.to_string_lossy(), gateway, unsafe { libc::getuid() });
    let file = guard_dir.join("tmux");
    let current = std::fs::metadata(&file).ok().filter(|m| m.permissions().mode() & 0o777 == 0o700).and_then(|_| std::fs::read_to_string(&file).ok());
    if current.as_deref() == Some(text.as_str()) {
        return Ok(());
    }
    let tmp = guard_dir.join(format!(".tmux.{}.{}", std::process::id(), uuid::Uuid::new_v4().simple()));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&tmp).and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = written.and_then(|_| std::fs::rename(&tmp, &file)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", file.display()));
    }
    Ok(())
}

/// `path` with the guard directory first (and nowhere else), the guard file
/// made sure of on the way. Whoever puts the directory on a PATH calls this
/// (ruling 209-1, amendment 3): a launch whose guard cannot be written still
/// proceeds, said once in the log, since the guard is a protection, not a
/// dependency (tenet 4).
pub(crate) fn first_on(path: &str) -> String {
    let guard = dir();
    if let Err(e) = ensure_in(&guard, &gateway_socket()) {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| eprintln!("projects: the tmux guard could not be made current ({e}); its directory stays first on agents' PATH, so an older guard file there keeps being used, and with none there tmux is found further down the PATH unguarded"));
    }
    prepend(&guard, path)
}

fn prepend(guard: &Path, path: &str) -> String {
    let rest = std::env::split_paths(path).filter(|p| p != guard);
    std::env::join_paths(std::iter::once(guard.to_path_buf()).chain(rest)).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string())
}

/// A recipe variable as a relaunch replays it: PATH gets the guard first, so a
/// recipe written before #209 carries it at its next launch (up, restore).
pub(crate) fn replayed<'a>(key: &str, value: &'a str) -> std::borrow::Cow<'a, str> {
    if key == "PATH" { first_on(value).into() } else { value.into() }
}

#[cfg(test)]
#[path = "tmux_guard_tests.rs"]
mod tests;
