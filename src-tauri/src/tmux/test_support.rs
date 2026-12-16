//! tmux.rs's serial-test scope (`test_support`), moved verbatim from tmux.rs (board #220: a move-only commit that makes room in that file).
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, MutexGuard, OnceLock};

    fn lock() -> &'static Mutex<()> {
        static L: OnceLock<Mutex<()>> = OnceLock::new();
        L.get_or_init(|| Mutex::new(()))
    }

    pub const PARALLEL_MESSAGE: &str = "tmux-touching tests must run SEQUENTIALLY (incident 2026-10-12 05:51: a bare `cargo test --lib` killed the developer's default tmux server and every session on the host). Run `pnpm run test:rust`, or `cargo test … -- --test-threads=1`.";

    pub const UNISOLATED_MESSAGE: &str = "tmux-touching tests must run in an ISOLATED tmux environment — TMUX and TMUX_PANE unset, TMUX_TMPDIR set to a throwaway directory (incident 2026-10-12 07:12: a test run in the developer's own shell killed the real default tmux server). Run `pnpm run test:rust`, which sets this up, or wrap cargo in `env -u TMUX -u TMUX_PANE TMUX_TMPDIR=$(mktemp -d)`.";

    /// Is this test process kept away from any real tmux: no `$TMUX`
    /// (inherited pane), no `$TMUX_PANE`, and a `$TMUX_TMPDIR` so the
    /// "default" server it could reach is one under a throwaway dir, not the
    /// user's `/tmp/tmux-<uid>/default`. Pure; the shapes are tested.
    pub fn isolated_run(tmux: Option<&str>, tmux_pane: Option<&str>, tmux_tmpdir: Option<&str>) -> bool {
        tmux.is_none() && tmux_pane.is_none() && tmux_tmpdir.map(|d| !d.trim().is_empty()).unwrap_or(false)
    }

    fn this_run_is_isolated() -> bool {
        isolated_run(
            std::env::var("TMUX").ok().as_deref(),
            std::env::var("TMUX_PANE").ok().as_deref(),
            std::env::var("TMUX_TMPDIR").ok().as_deref(),
        )
    }

    /// Is this test run serial, by what libtest itself reads: the binary's
    /// argv (`--test-threads=N` / `--test-threads N`; last one wins, as in
    /// libtest), else `RUST_TEST_THREADS`, else libtest's default — the
    /// machine's parallelism. A bare `--` ENDS libtest's option parsing and
    /// everything after it is a test-name filter (measured 2026-10-12:
    /// `--test-threads=4 -- --test-threads=1` runs 4 threads), so the scan
    /// stops there too — a `--test-threads=1` in the filter zone is a filter,
    /// not a promise (reviewer P1 on 6e166901). Pure; the shapes are tested.
    pub fn serial_run(args: impl IntoIterator<Item = String>, env_threads: Option<&str>, parallelism: usize) -> bool {
        let mut from_args: Option<String> = None;
        let mut args = args.into_iter();
        while let Some(a) = args.next() {
            if a == "--" {
                break;
            }
            if let Some(v) = a.strip_prefix("--test-threads=") {
                from_args = Some(v.to_string());
            } else if a == "--test-threads" {
                from_args = args.next();
            }
        }
        let threads = from_args.as_deref().or(env_threads).and_then(|v| v.trim().parse::<usize>().ok());
        match threads {
            Some(n) => n == 1,
            None => parallelism == 1,
        }
    }

    fn this_run_is_serial() -> bool {
        serial_run(
            std::env::args(),
            std::env::var("RUST_TEST_THREADS").ok().as_deref(),
            std::thread::available_parallelism().map(|n| n.get()).unwrap_or(usize::MAX),
        )
    }

    /// The one scope a test holds while it touches the process-global tmux
    /// socket: lock + snapshot on open, restore then unlock on close.
    pub struct GlobalSocket {
        snapshot: Option<String>,
        _hold: MutexGuard<'static, ()>,
    }

    impl GlobalSocket {
        /// Refuses a parallel or an unisolated run BEFORE taking the lock or
        /// reading anything — the two incidents, each its own check.
        pub fn hold() -> Self {
            assert!(this_run_is_serial(), "{}", PARALLEL_MESSAGE);
            assert!(this_run_is_isolated(), "{}", UNISOLATED_MESSAGE);
            // Serial by contract; a second taker can only be a bug in a
            // test holding two scopes, and that would deadlock here rather
            // than pass. The message names the rule for that case too.
            let hold = match lock().try_lock() {
                Ok(g) => g,
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => panic!("a GlobalSocket scope is already open on another thread — {}", PARALLEL_MESSAGE),
            };
            Self { snapshot: super::get_socket(), _hold: hold }
        }

        /// The only sanctioned write to the global from a test.
        pub fn set(&self, socket: Option<String>) {
            super::set_socket(socket);
        }

        pub fn get(&self) -> Option<String> {
            super::get_socket()
        }
    }

    impl Drop for GlobalSocket {
        fn drop(&mut self) {
            // Restore first; the lock (`_hold`) is released after this body.
            super::set_socket(self.snapshot.take());
        }
    }

    /// The prefix every private test server's socket carries.
    pub const PRIVATE_PREFIX: &str = "tmm-test-";

    /// What `destroy_private_server` checks, as a pure predicate: the socket
    /// is an absolute path INSIDE `temp` whose file name starts with
    /// `PRIVATE_PREFIX`, and is not `implicit` (the server a bare `tmux` would
    /// reach from this process). That is "a private test server's" — the
    /// temp dir and the prefix are where and how `PrivateServer` creates them;
    /// it does not prove THIS test created it, and does not claim to.
    pub fn is_private_socket(socket: &Path, temp: &Path, implicit: &Path) -> bool {
        let name = socket.file_name().and_then(|n| n.to_str()).unwrap_or("");
        socket.is_absolute() && socket.starts_with(temp) && name.starts_with(PRIVATE_PREFIX) && socket != implicit
    }

    /// `is_private_socket` for `socket`, against this process's temp dir and implicit socket: what
    /// `destroy_private_server` refuses by, and what the reaper's test helper asks first (#231).
    pub fn is_private_test_socket(socket: &str) -> bool {
        // temp-dir: allow (this guard DEFINES a private test socket as one under the temp dir)
        is_private_socket(Path::new(socket), &std::env::temp_dir(), &super::implicit_socket())
    }

    /// `kill-server` on exactly `socket`, named on the command line. Refuses,
    /// with a panic a test cannot shrug off, anything `is_private_socket`
    /// does not accept.
    pub fn destroy_private_server(socket: &str) -> Result<String, String> {
        assert!(
            is_private_test_socket(socket),
            "refusing to kill-server on {socket:?}: not a private test server (an absolute {PRIVATE_PREFIX}* path under {}, and never the implicit socket)",
            std::env::temp_dir().display() // temp-dir: allow (the same guard's message)
        );
        super::run_tmux_on(Some(socket), &["kill-server"])
    }

    /// A tmux server on its own socket under the temp dir, destroyed when
    /// dropped — on a passing test and on an assertion failure alike, so no
    /// test leaves a server behind. It never touches the global.
    pub struct PrivateServer {
        pub socket: String,
    }

    impl PrivateServer {
        pub fn new(tag: &str) -> Self {
            let socket: PathBuf = crate::config::test_scratch(&format!("{PRIVATE_PREFIX}{tag}")).with_extension("sock");
            let socket = socket.to_string_lossy().to_string();
            let _ = destroy_private_server(&socket);
            Self { socket }
        }

        pub fn run(&self, args: &[&str]) -> Result<String, String> {
            super::run_tmux_on(Some(&self.socket), args)
        }
    }

    impl Drop for PrivateServer {
        fn drop(&mut self) {
            let _ = destroy_private_server(&self.socket);
            let _ = std::fs::remove_file(&self.socket);
        }
    }

    /// A private server that production code under test will reach: its
    /// socket is set as the global for the test's body, through the scope
    /// the test holds. `Drop` destroys the server by ITS socket — the global
    /// is not consulted — and puts the global back to what it was when this
    /// started; the scope's own drop restores the test's entry value after.
    ///
    /// Drop ORDER is part of the contract (board #349 item 6, incident
    /// 07:12): the server is destroyed FIRST, while the global still names
    /// it, and only then is the global put back. With the explicit `-S` the
    /// order changes nothing; it is the layer that holds if the `-S` is ever
    /// lost — then a kill that reads the global still finds this server's
    /// socket there, not whatever the restore would have put back (at 07:12:
    /// `None`, the developer's default). Rust drops fields in declaration
    /// order after the `Drop` body, so `server` is declared first AND the
    /// body destroys it explicitly before touching the global; the test
    /// `a_private_tmux_destroys_before_its_scope_restores` pins the order.
    pub struct PrivateTmux<'g> {
        server: Option<PrivateServer>,
        socket: String,
        guard: &'g GlobalSocket,
        previous: Option<String>,
    }

    impl<'g> PrivateTmux<'g> {
        pub fn start(guard: &'g GlobalSocket, tag: &str) -> Self {
            let server = PrivateServer::new(tag);
            let socket = server.socket.clone();
            let previous = guard.get();
            guard.set(Some(socket.clone()));
            Self { server: Some(server), socket, guard, previous }
        }

        pub fn socket(&self) -> &str {
            &self.socket
        }

        /// Run a command on this private server, by its socket.
        pub fn run(&self, args: &[&str]) -> Result<String, String> {
            super::run_tmux_on(Some(&self.socket), args)
        }

        /// `start_session` on this private server.
        pub fn start_session(&self, rig: &str, args: &[&str]) {
            start_session(rig, Some(&self.socket), args)
        }

        /// A private server whose socket sits in a directory that does not exist, so no tmux
        /// server can start there and nothing live is contacted: the controlled failed start a
        /// rig's negative row is staged with (board #231). Its file name keeps the private prefix,
        /// so `destroy_private_server` accepts it (and finds nothing to kill).
        pub fn start_unstartable(guard: &'g GlobalSocket) -> Self {
            Self::start(guard, "no-such-dir/tmm-test-unstartable")
        }
    }

    /// Board #231 (ruling 231-1 (2)(i)): a rig's session starts here or the test FAILS BY NAME.
    /// Rust's summary has no skipped count, so a rig that returned None when tmux could not
    /// start its session let the test return early and read as a pass. `rig` names the fixture;
    /// the panic carries tmux's exit status and stderr. `socket` is the server the rig starts on
    /// (`None`: the run's default, whatever the process global resolves to). tmux's own status
    /// is not enough (measured in the runner on tmux 3.2a: `new-session -d` on a socket it cannot
    /// create exits 0 with an empty stderr; 3.6a prints its diagnostic and exits 0, board #508),
    /// so the session `-s` names is then asked for on the same server, exactly.
    pub fn start_session(rig: &str, socket: Option<&str>, args: &[&str]) {
        // The session's name first, before tmux runs: without it the exact check below cannot be
        // made, and the status alone passes a dead start (#231, the leader's F2).
        let name = args.iter().position(|a| *a == "-s").and_then(|i| args.get(i + 1)).unwrap_or_else(|| panic!("{rig}: start_session needs the session's name (`-s <name>`) to check that it started; nothing was run"));
        let said = |out: &std::process::Output| format!("{}, stderr {:?}", out.status, String::from_utf8_lossy(&out.stderr).trim());
        let out = super::run_tmux_raw(socket, args).unwrap_or_else(|e| panic!("{rig}: tmux could not be run to start its session ({e}); {NEVER_PASSES}"));
        if !out.status.success() {
            panic!("{rig}: its tmux session did not start ({}); {NEVER_PASSES}", said(&out));
        }
        let there = super::run_tmux_raw(socket, &["has-session", "-t", &super::exact_session(name)]).unwrap_or_else(|e| panic!("{rig}: tmux could not be run to find its session ({e}); {NEVER_PASSES}"));
        if !there.status.success() {
            panic!("{rig}: its tmux session did not start (new-session: {}; has-session: {}); {NEVER_PASSES}", said(&out), said(&there));
        }
    }

    const NEVER_PASSES: &str = "a test never passes without its session (testing.md § A row that did not run does not pass)";

    impl Drop for PrivateTmux<'_> {
        fn drop(&mut self) {
            // 1. destroy the server, by its own socket, while the global still
            //    names it; 2. only then put the global back.
            drop(self.server.take());
            self.guard.set(self.previous.take());
        }
    }
