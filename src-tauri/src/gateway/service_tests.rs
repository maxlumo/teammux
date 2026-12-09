//! The gateway service's render, grammar and install tests (moved unchanged out of service.rs,
//! board #154, the file-size rule of code-quality.md § 2).

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

fn spec_with(exe: &str, root: &str) -> Spec {
    Spec {
        name: "tmux-mobile-gateway-test.service".into(),
        id: Identity { exe: exe.into(), config_home: root.into() },
        path_env: "/usr/bin:/bin".into(),
        locale: Vec::new(),
        home: "/home/u".into(),
        log: "/home/u/.config/tmux-mobile/gateway.log".into(),
    }
}

/// Board #472, B1: the log is under the root the process CHOSE, not under a name rebuilt
/// from the XDG base. Two roots on the same base give two different logs.
#[test]
fn the_log_lives_in_the_chosen_root_not_in_a_name_rebuilt_from_the_base() {
    let home = crate::config::test_scratch("tmm-log-root");
    let (sys, _) = fake(&home, true);
    for root in ["teammux", "tmux-mobile"] {
        let sys = Sys { root: home.join(".config").join(root), ..fake(&home, true).0 };
        assert_eq!(sys.spec("x.test").log, home.join(".config").join(root).join("gateway.log").to_string_lossy(), "{root}");
    }
    assert!(sys.spec("x.test").log.ends_with("/gateway.log"));
}

#[test]
fn systemd_quoting_escapes_specifiers_expansion_quotes_and_backslashes() {
    assert_eq!(systemd_arg("/opt/tmm"), "\"/opt/tmm\"");
    assert_eq!(systemd_arg("/a b/%h/$X/\"q\"\\z"), "\"/a b/%%h/$$X/\\\"q\\\"\\\\z\"");
    assert_eq!(systemd_env("PATH", "/a b:%p:$HOME"), "Environment=\"PATH=/a b:%%p:$HOME\"");
    assert!(render_systemd(&spec_with("/bin/tmm\nExecStartPre=/bin/rm", "/r")).is_err(), "a newline cannot smuggle a directive");
}

#[test]
fn a_rendered_unit_and_plist_read_back_as_the_same_identity() {
    // `$$` in a root must stay `$$` (Environment= does not fold it), `%` doubles.
    let s = spec_with("/home/u/My Tools/$tmm", "/home/u/.config $$x/%y");
    let unit = render_systemd(&s).unwrap();
    assert!(unit.contains("ExecStart=\"/home/u/My Tools/$$tmm\" gateway start --service\n"));
    assert!(unit.contains("Environment=\"XDG_CONFIG_HOME=/home/u/.config $$x/%%y\"\n"));
    assert!(!unit.contains("sh -c") && !unit.to_lowercase().contains("token"), "no shell, no secret");
    assert_eq!(unit_identity(&unit), Ok(s.id.clone()));
    let plist = render_plist(&s).unwrap();
    assert_eq!(plist_identity(plist.as_bytes(), &s.name), Ok(s.id.clone()));
    let odd = spec_with("/a&b/<tmm>", "/r'\"");
    assert_eq!(plist_identity(render_plist(&odd).unwrap().as_bytes(), &odd.name), Ok(odd.id), "XML round-trips");
}

/// Board #154: the service carries the installing shell's locale (LANG, LC_ALL, LC_CTYPE, each
/// only when set), beside PATH, in both init systems; the grammar accepts exactly those keys.
#[test]
fn the_locale_is_rendered_when_set_and_read_back_as_ours_in_both_init_systems() {
    let bare = spec_with("/opt/tmm", "/home/u/.config");
    let with = Spec { locale: vec![("LANG".into(), "en_US.UTF-8".into()), ("LC_CTYPE".into(), "zh_CN.UTF-8".into())], ..bare.clone() };
    let unit = render_systemd(&with).unwrap();
    assert!(unit.contains("Environment=\"PATH=/usr/bin:/bin\"\nEnvironment=\"LANG=en_US.UTF-8\"\nEnvironment=\"LC_CTYPE=zh_CN.UTF-8\"\nRestart="), "{unit}");
    assert!(!unit.contains("LC_ALL"), "an unset variable is not written");
    assert_eq!(unit_identity(&unit), Ok(with.id.clone()));
    let plist = render_plist(&with).unwrap();
    assert!(plist.contains("<key>LANG</key>\n\t\t<string>en_US.UTF-8</string>"), "{plist}");
    assert!(plist.contains("<key>LC_CTYPE</key>") && !plist.contains("LC_ALL"));
    assert_eq!(plist_identity(plist.as_bytes(), &with.name), Ok(with.id.clone()));
    // Without any, both read as before: no locale line at all.
    let old_unit = render_systemd(&bare).unwrap();
    assert!(!old_unit.contains("LANG") && !old_unit.contains("LC_"));
    assert_eq!(unit_identity(&old_unit), Ok(bare.id.clone()), "a unit from before #154 is still ours");
    let old_plist = render_plist(&bare).unwrap();
    assert!(!old_plist.contains("LANG"));
    assert_eq!(plist_identity(old_plist.as_bytes(), &bare.name), Ok(bare.id.clone()));
    // ...and a plain install of it is an Update (it gains the locale), never a Refuse.
    let ours = OnDisk::Ours { bytes: old_unit.into_bytes() };
    assert_eq!(plan(&ours, &unit), Plan::Update);
    // Validated like every other value.
    for bad in ["en_US.UTF-8\nUser=root", "C\0", "x\r"] {
        let s = Spec { locale: vec![("LC_ALL".into(), bad.into())], ..bare.clone() };
        assert!(render_systemd(&s).is_err() && render_plist(&s).is_err(), "{bad:?}");
    }
    // All three, in their fixed order.
    let all = Spec { locale: vec![("LANG".into(), "C.UTF-8".into()), ("LC_ALL".into(), "C.UTF-8".into()), ("LC_CTYPE".into(), "C.UTF-8".into())], ..bare.clone() };
    assert_eq!(unit_identity(&render_systemd(&all).unwrap()), Ok(all.id.clone()));
    assert_eq!(plist_identity(render_plist(&all).unwrap().as_bytes(), &all.name), Ok(all.id.clone()));
    // The grammar still refuses any other locale-looking key, in both.
    let svc = "[Service]\n";
    for k in ["LC_MESSAGES", "LANGUAGE", "lang"] {
        assert!(unit_identity(&old_unit_with(&bare, svc, k)).is_err(), "systemd {k}");
        let mut d = plist::Value::from_reader(std::io::Cursor::new(render_plist(&bare).unwrap().into_bytes())).unwrap();
        d.as_dictionary_mut().unwrap().get_mut("EnvironmentVariables").unwrap().as_dictionary_mut().unwrap().insert(k.into(), plist::Value::String("C.UTF-8".into()));
        let mut out = Vec::new();
        d.to_writer_xml(&mut out).unwrap();
        assert!(plist_identity(&out, &bare.name).is_err(), "launchd {k}");
    }
}
fn old_unit_with(s: &Spec, svc: &str, key: &str) -> String {
    render_systemd(s).unwrap().replace(svc, &format!("{svc}Environment=\"{key}=C.UTF-8\"\n"))
}

/// Board #154: what the installing process has, as the service will get it: each of the three
/// only when set and not empty, in a fixed order.
#[test]
fn the_locale_taken_from_an_environment_is_the_three_keys_that_are_set() {
    let env = |k: &str| match k { "LANG" => Some("en_US.UTF-8".to_string()), "LC_ALL" => Some(String::new()), "LC_MESSAGES" => Some("C".into()), _ => None };
    assert_eq!(locale_from(env), vec![("LANG".to_string(), "en_US.UTF-8".to_string())]);
    assert_eq!(locale_from(|_| None), Vec::<(String, String)>::new());
}

#[test]
fn identity_is_structural_and_strict() {
    let s = spec_with("/opt/tmm", "/home/u/.config");
    let unit = render_systemd(&s).unwrap();
    // Only [Service] is identity: our root in [Install] cannot make a
    // unit whose real [Service] root is elsewhere look like ours.
    let elsewhere = unit.replace("XDG_CONFIG_HOME=/home/u/.config", "XDG_CONFIG_HOME=/elsewhere");
    let in_install = format!("{elsewhere}Environment=\"XDG_CONFIG_HOME=/home/u/.config\"\n");
    assert!(unit_identity(&in_install).is_err(), "[Install] Environment= is not identity");
    assert_eq!(unit_identity(&elsewhere).unwrap().config_home, "/elsewhere", "the [Service] value is the one read");
    // Syntax we do not interpret is never ours.
    let svc = "[Service]\n";
    for (what, bad) in [
        ("a duplicate key", unit.replace(svc, &format!("{svc}Environment=\"XDG_CONFIG_HOME=/elsewhere\"\n"))),
        ("leading whitespace", unit.replace(svc, &format!("{svc}  Environment=\"XDG_CONFIG_HOME=/elsewhere\"\n"))),
        ("a continuation", unit.replace(" gateway start --service", " gateway start --service \\\n  --evil")),
        ("a second [Service]", format!("{unit}[Service]\nExecStartPre=/bin/true\n")),
        ("an unknown key", unit.replace(svc, &format!("{svc}User=root\n"))),
        ("an injected variable", unit.replace(svc, &format!("{svc}Environment=\"LD_PRELOAD=/x.so\"\n"))),
        ("an ExecStart prefix", unit.replace("ExecStart=\"", "ExecStart=-\"")),
        ("a CR", unit.replace("[Service]\n", "[Service]\r\n")),
    ] {
        assert!(unit_identity(&bad).is_err(), "{what}: {bad}");
    }
    assert!(unit_identity(&format!("{unit}ExecStartPre=/bin/true\n")).is_err(), "an extra pre-step is not ours");
    assert!(unit_identity(&format!("{unit}EnvironmentFile=/x\n")).is_err());
    assert!(unit_identity(&unit.replace("ExecStart=", "ExecStart=\"/x\" gateway start --service\nExecStart=")).is_err(), "two ExecStart");
    // systemd decodes `\t`, `\n`, … to other bytes: only our own escapes
    // (`\\`, `\"`) read back, so these name another exe / another root.
    assert!(unit_identity(&unit.replace("\"/opt/tmm\"", "\"/opt/\\tmm\"")).is_err(), "\\t is a TAB to systemd");
    assert!(unit_identity(&unit.replace("XDG_CONFIG_HOME=/home/u/.config", "XDG_CONFIG_HOME=/home/u/.co\\nfig")).is_err(), "\\n is a newline to systemd");
    // systemd decodes `\t`, `\n`, … to other bytes: only our own escapes read back.
    assert!(unit_identity(&unit.replace("\"/opt/tmm\"", "\"/opt/\\tmm\"")).is_err(), "\\t is a TAB to systemd, not /opt/tmm");
    assert!(unit_identity(&unit.replace("XDG_CONFIG_HOME=/home/u/.config", "XDG_CONFIG_HOME=/home/u/.co\\nfig")).is_err(), "\\n is a newline to systemd");
    assert!(unit_identity(&unit.replace(" --service", "")).is_err(), "not the managed start");
    // plist: Label must be this name; the whole argv must be ours.
    let plist = render_plist(&s).unwrap();
    assert!(plist_identity(plist.as_bytes(), "other.label").is_err(), "Label mismatch");
    let wrong_argv = plist.replace("<string>--service</string>", "<string>--evil</string>");
    assert!(plist_identity(wrong_argv.as_bytes(), &s.name).is_err());
    let extra_argv = plist.replace("<string>--service</string>", "<string>--service</string>\n\t\t<string>x</string>");
    assert!(plist_identity(extra_argv.as_bytes(), &s.name).is_err());
    // Program decides what launchd runs; any key tmm does not write is not ours.
    let program = plist.replace("<key>ProgramArguments</key>", "<key>Program</key>\n\t<string>/other/exe</string>\n\t<key>ProgramArguments</key>");
    assert!(plist_identity(program.as_bytes(), &s.name).unwrap_err().contains("Program"), "Program=/other");
    let workdir = plist.replace("<key>RunAtLoad</key>", "<key>WorkingDirectory</key>\n\t<string>/x</string>\n\t<key>RunAtLoad</key>");
    assert!(plist_identity(workdir.as_bytes(), &s.name).is_err());
    let preload = plist.replace("<key>HOME</key>", "<key>DYLD_INSERT_LIBRARIES</key>\n\t\t<string>/x.dylib</string>\n\t\t<key>HOME</key>");
    assert!(plist_identity(preload.as_bytes(), &s.name).is_err(), "an injected variable");
    // A binary plist is parsed, not mistaken for absent.
    let mut bin = Vec::new();
    plist::Value::from_reader(std::io::Cursor::new(plist.as_bytes())).unwrap().to_writer_binary(&mut bin).unwrap();
    assert_eq!(plist_identity(&bin, &s.name), Ok(s.id.clone()));
    // The #313 hand-written plist.
    let old = "<plist><dict><key>Label</key><string>cc.voka.tmux-mobile</string><key>ProgramArguments</key><array><string>/Users/clawd/workplace/tmux-mobile/src-tauri/target/release/server</string></array></dict></plist>";
    assert!(plist_identity(old.as_bytes(), LABEL).is_err());
}

#[test]
fn names_are_bare_and_the_test_name_never_addresses_the_real_one() {
    for bad in ["", "../x.service", "a/b.service", ".hidden.service", "-x.service", "a..b.service", "x.service\n", "x y.service"] {
        assert!(valid_name(bad, false).is_err(), "{bad:?}");
    }
    assert!(valid_name("tmux-mobile-gateway", false).is_err(), "Linux needs .service");
    assert!(valid_name(UNIT, false).is_ok() && valid_name(LABEL, true).is_ok() && valid_name("cc.voka.tmux-mobile.test", true).is_ok());
    let home = Path::new("/home/u");
    for mac in [false, true] {
        let real = file_for(if mac { LABEL } else { UNIT }, mac, home);
        let test = file_for(if mac { "cc.voka.tmux-mobile.test" } else { "tmux-mobile-gateway-test.service" }, mac, home);
        assert_ne!(real.file_name(), test.file_name(), "exact names, no prefix match");
    }
}

// ─── Native operations against a fake system ────────────────────────────

/// A fake init system: records calls; `fail` makes a command fail;
/// `pid` is what `show`/`print` reports; the probe answers `verdict`.
struct Fake {
    calls: Rc<RefCell<Vec<String>>>,
    fail: Rc<RefCell<Vec<&'static str>>>,
    pid: Rc<RefCell<Option<u32>>>,
    verdict: Rc<RefCell<Verdict>>,
    loaded: Rc<RefCell<bool>>,
    /// Something unrelated on the port: the probe answers this no matter what runs.
    occupant: Rc<RefCell<Option<Verdict>>>,
    /// What the manager has LOADED for KillMode (follows the file only on daemon-reload).
    kill_mode: Rc<RefCell<Option<String>>>,
    /// When set, the verbatim answer to `show --property=ActiveState,MainPID`
    /// (a manager in a transitional state, or answering with a missing or
    /// unparseable field).
    state_answer: Rc<RefCell<Option<String>>>,
    /// A drop-in: when set, the manager reports THIS KillMode whatever the
    /// unit file says, reload or not — the way a drop-in overrides.
    drop_in_kill_mode: Rc<RefCell<Option<String>>>,
    /// What the manager has LOADED for OOMPolicy (follows the file only on daemon-reload), board #438.
    oom_policy: Rc<RefCell<Option<String>>>,
    /// A drop-in pinning OOMPolicy whatever the file says.
    drop_in_oom_policy: Rc<RefCell<Option<String>>>,
    /// Replaces the OOMPolicy line of the manager's `show` answer: `Some("")` omits it (a
    /// manager that does not know the property), `Some("OOMPolicy=")` is an empty value.
    oom_line: Rc<RefCell<Option<String>>>,
    /// Board #156: a stop that RETURNS while the stopped process still exits: for this many
    /// sleeps after a stop its pid is alive and its listener accepts TCP but speaks no
    /// WebSocket (clawdbjs, 2026-11-17 11:27). `usize::MAX`: it never goes.
    dying_for: Rc<RefCell<usize>>,
    dying: Rc<RefCell<Option<(u32, usize)>>>,
    /// Board #156 round 1: the next `launchctl print` calls, in order: `true` FAILS with an error
    /// that is not launchd's not-loaded answer (a read that could not tell); once used up, the
    /// fake answers from its state again.
    print_fails: Rc<RefCell<std::collections::VecDeque<bool>>>,
    /// Board #156 round 2 (reviewer note 15): a dying old process that has already CLOSED its
    /// listener: alive, but the port is free.
    listener_closed: Rc<RefCell<bool>>,
}

fn fake(home: &Path, mac: bool) -> (Sys, Fake) {
    let f = Fake {
        calls: Rc::default(), fail: Rc::default(), pid: Rc::new(RefCell::new(None)),
        verdict: Rc::new(RefCell::new(Verdict::None)), loaded: Rc::new(RefCell::new(false)), occupant: Rc::default(),
        kill_mode: Rc::new(RefCell::new(None)),
        state_answer: Rc::new(RefCell::new(None)),
        drop_in_kill_mode: Rc::new(RefCell::new(None)),
        oom_policy: Rc::new(RefCell::new(None)),
        drop_in_oom_policy: Rc::new(RefCell::new(None)),
        oom_line: Rc::default(),
        dying_for: Rc::new(RefCell::new(0)),
        dying: Rc::new(RefCell::new(None)),
        print_fails: Rc::default(),
        listener_closed: Rc::default(),
    };
    let listener_closed = f.listener_closed.clone();
    let print_fails = f.print_fails.clone();
    let (dying_for, dying) = (f.dying_for.clone(), f.dying.clone());
    let (dying_alive, dying_probe, dying_sleep, dying_start) = (f.dying.clone(), f.dying.clone(), f.dying.clone(), f.dying.clone());
    let occupant = f.occupant.clone();
    let (calls, fail, pid, verdict, loaded) = (f.calls.clone(), f.fail.clone(), f.pid.clone(), f.verdict.clone(), f.loaded.clone());
    let kill_mode = f.kill_mode.clone();
    let state_answer = f.state_answer.clone();
    let drop_in = f.drop_in_kill_mode.clone();
    let (oom_policy, drop_in_oom) = (f.oom_policy.clone(), f.drop_in_oom_policy.clone());
    let oom_line_override = f.oom_line.clone();
    let unit_file = file_for(if mac { LABEL } else { N }, mac, home);
    let (pid2, verdict2) = (f.pid.clone(), f.verdict.clone());
    let sys = Sys {
        mac,
        home: home.to_path_buf(),
        uid: "501".into(),
        me: Identity { exe: "/opt/tmm".into(), config_home: home.join(".config").to_string_lossy().into() },
        root: home.join(".config").join("tmux-mobile"),
        path_env: "/usr/bin".into(),
        locale_env: Vec::new(),
        run: Box::new(move |cmd, args| {
            let line = format!("{cmd} {}", args.join(" "));
            calls.borrow_mut().push(line.clone());
            if let Some(f) = fail.borrow().iter().find(|f| line.contains(**f)) {
                return Err(format!("{f} failed"));
            }
            let verb = args.iter().find(|a| ["enable", "disable", "restart", "bootstrap", "bootout", "kickstart", "show", "print", "daemon-reload"].contains(a)).copied().unwrap_or("");
            match verb {
                // The manager re-reads the unit FILE here, and only here —
                // the measured behaviour on this host (2026-10-12): a
                // running unit's KillMode follows the file after a reload.
                "daemon-reload" => {
                    *kill_mode.borrow_mut() = std::fs::read_to_string(&unit_file).ok().and_then(|t| unit_kill_mode(&t));
                    *oom_policy.borrow_mut() = std::fs::read_to_string(&unit_file).ok().and_then(|t| unit_oom_policy(&t));
                    Ok(String::new())
                }
                // #156: a start while a stopped process still holds the port fails to bind and
                // exits; launchd's KeepAlive retries only after its throttle (10 s), past the wait.
                "enable" | "bootstrap" | "restart" | "kickstart" if dying_start.borrow().is_some() => {
                    *loaded.borrow_mut() = true;
                    *pid.borrow_mut() = None;
                    Ok(String::new())
                }
                "enable" | "bootstrap" | "restart" | "kickstart" => {
                    *loaded.borrow_mut() = true;
                    let next = pid.borrow().map(|p| p + 1).unwrap_or(100);
                    *pid.borrow_mut() = Some(next);
                    *verdict.borrow_mut() = Verdict::Ours { machine_id: "m".into(), url: "ws://x".into(), build: None, lockout: None, listen: None , keys: None };
                    Ok(String::new())
                }
                "disable" | "bootout" => {
                    *loaded.borrow_mut() = false;
                    let was = *pid.borrow();
                    if let (Some(p), n) = (was, *dying_for.borrow()) { if n > 0 { *dying.borrow_mut() = Some((p, n)); } }
                    *pid.borrow_mut() = None;
                    *verdict.borrow_mut() = Verdict::None;
                    Ok(String::new())
                }
                "show" if args.iter().any(|a| *a == "--property=ActiveState,MainPID") && state_answer.borrow().is_some() => {
                    Ok(state_answer.borrow().clone().unwrap())
                }
                "show" => {
                    let p = *pid.borrow();
                    let l = *loaded.borrow();
                    // The manager's KillMode: a drop-in wins, else what it
                    // loaded, else systemd's default.
                    let km = drop_in.borrow().clone().or_else(|| kill_mode.borrow().clone()).unwrap_or_else(|| "control-group".to_string());
                    let oom = drop_in_oom.borrow().clone().or_else(|| oom_policy.borrow().clone()).unwrap_or_else(|| "stop".to_string());
                    let oom_line = match oom_line_override.borrow().clone() {
                        Some(l) if l.is_empty() => String::new(),
                        Some(l) => format!("{l}\n"),
                        None => format!("OOMPolicy={oom}\n"),
                    };
                    Ok(format!("ActiveState={}\nMainPID={}\nLoadState={}\nUnitFileState={}\nKillMode={km}\n{oom_line}",
                        if p.is_some() { "active" } else { "inactive" }, p.unwrap_or(0),
                        if l { "loaded" } else { "not-found" }, if l { "enabled" } else { "" }))
                }
                "print" if print_fails.borrow_mut().pop_front() == Some(true) => Err("launchctl print: Input/output error".into()),
                "print" => match (*loaded.borrow(), *pid.borrow()) {
                    (false, _) => Err("Could not find service \"x\" in domain for port".into()),
                    (true, Some(p)) => Ok(format!("state = running\npid = {p}\n")),
                    (true, None) => Ok("state = waiting\n".into()),
                },
                _ => Ok(String::new()),
            }
        }),
        probe: Box::new(move || {
            if let Some(o) = occupant.borrow().clone() { return o; }
            if dying_probe.borrow().is_some() && !*listener_closed.borrow() { return Verdict::Occupied("ws://127.0.0.1:9899 is not a WebSocket server".into()); }
            verdict2.borrow().clone()
        }),
        alive: Box::new(move |p| dying_alive.borrow().is_some_and(|(d, _)| d == p)),
        sleep: Box::new(move |_| {
            let _ = &pid2;
            let mut d = dying_sleep.borrow_mut();
            if let Some((p, n)) = *d { *d = if n == usize::MAX { Some((p, n)) } else if n <= 1 { None } else { Some((p, n - 1)) }; }
        }),
    };
    (sys, f)
}

fn scratch(tag: &str) -> PathBuf {
    let d = crate::config::test_scratch(&format!("svc-{tag}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
const N: &str = "tmux-mobile-gateway-test.service";

#[test]
fn install_creates_waits_for_our_instance_and_is_a_no_op_the_second_time() {
    let home = scratch("create");
    let (sys, f) = fake(&home, false);
    assert_eq!(install(&sys, N, false), Ok(Done::Installed(100)));
    assert!(sys.file(N).exists());
    f.calls.borrow_mut().clear();
    assert_eq!(install(&sys, N, false), Ok(Done::AlreadyRunning(100)), "same bytes and running");
    assert!(!f.calls.borrow().iter().any(|c| c.contains("enable") || c.contains("disable") || c.contains("restart")), "{:?}", f.calls.borrow());
    assert_eq!(restart(&sys, N), Ok(101), "restart is the forced one");
    assert_eq!(uninstall(&sys, N), Ok(true));
    assert!(!sys.file(N).exists());
    std::fs::remove_dir_all(&home).ok();
}

/// Board #350: the unit we write must not take down the tmux servers
/// the gateway forked when it is restarted. Pinned on the rendered text,
/// since the live effect (a cgroup kill) cannot be measured in a test.
#[test]
fn the_rendered_unit_keeps_children_alive_across_a_restart() {
    let text = render_systemd(&spec_with("/t/tmm", "/h/.config")).unwrap();
    let service = text.split("[Service]").nth(1).unwrap().split("[Install]").next().unwrap();
    assert!(service.contains("\nKillMode=process\n"), "KillMode=process, in [Service]:\n{text}");
    assert_eq!(service.matches("KillMode=").count(), 1);
    assert!(service.contains("\nRestart=on-failure\n"), "the restart policy stays");
    assert_eq!(unit_kill_mode(&text).as_deref(), Some(KILL_MODE));
    // And it is still OURS by the strict grammar — a key we write.
    assert_eq!(unit_identity(&text).unwrap(), Identity { exe: "/t/tmm".into(), config_home: "/h/.config".into() });
    // `none` would also keep children alive, but would never end a wedged
    // gateway: it is not what we write, and reads as a gap.
    let none = text.replace("KillMode=process", "KillMode=none");
    assert_eq!(unit_kill_mode(&none).as_deref(), Some("none"));
    assert!(kill_mode_warning(N, Some("none")).contains("KillMode=none"));
    assert!(kill_mode_warning(N, None).contains("control-group"), "the default is named when the key is absent");
    assert!(kill_mode_warning(N, None).contains("tmm gateway install") && kill_mode_warning(N, None).contains("daemon-reload"), "and so is the way out, which stops nothing");
    assert!(!kill_mode_warning(N, Some("none")).contains("kill every tmux"), "none spares the children and the warning says so");
}

/// A unit of ours from before #350 (no KillMode=) is OURS, is reported as
/// unprotected by `status` from the MANAGER's effective value, and
/// `install` protects it IN PLACE — write, daemon-reload, read back — with
/// no stop and no restart. The stop boundary refuses until the manager
/// confirms `process`.
#[test]
fn a_pre_350_unit_is_protected_in_place_without_a_stop() {
    let home = scratch("protect");
    let (sys, f) = fake(&home, false);
    assert_eq!(install(&sys, N, false), Ok(Done::Installed(100)));
    assert_eq!(protection_warning(&sys, N), None, "a fresh unit is protected");
    assert_eq!(sys.effective_kill_mode(N).as_deref(), Some("process"), "and the manager says so");
    // What this host had: the pre-#350 file, loaded by a manager with the default.
    let file = sys.file(N);
    let text = std::fs::read_to_string(&file).unwrap();
    let old = text.replace(&format!("KillMode={KILL_MODE}\n"), "");
    std::fs::write(&file, &old).unwrap();
    *f.kill_mode.borrow_mut() = None;
    assert!(matches!(read_on_disk(&file, N, &sys.me, false), OnDisk::Ours { .. }), "still ours: same identity");
    assert_eq!(plan(&read_on_disk(&file, N, &sys.me, false), &render_systemd(&sys.spec(N)).unwrap()), Plan::Protect);
    let w = protection_warning(&sys, N).expect("status warns");
    assert!(w.contains("control-group") && w.contains("tmm gateway install"), "{w}");
    // Nothing of ours may stop it in this state.
    assert!(sys.stop_allowed(N).unwrap_err().contains("refusing to stop or restart"));
    assert!(restart(&sys, N).unwrap_err().contains("refusing to stop or restart"), "gateway:update's restart is refused");
    assert!(uninstall(&sys, N).unwrap_err().contains("refusing to stop or restart"), "and so is uninstall");

    // install: write + daemon-reload + read back; NO disable/enable/restart.
    f.calls.borrow_mut().clear();
    assert_eq!(install(&sys, N, false), Ok(Done::Protected(100)), "same pid: nothing restarted");
    let calls = f.calls.borrow().clone();
    assert!(calls.iter().any(|c| c.contains("daemon-reload")), "{calls:?}");
    assert!(!calls.iter().any(|c| c.contains("disable") || c.contains("enable") || c.contains("restart")), "no stop, no start: {calls:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "the protected text is on disk");
    assert_eq!(sys.effective_kill_mode(N).as_deref(), Some("process"), "and in effect");
    assert_eq!(protection_warning(&sys, N), None);
    assert_eq!(install(&sys, N, false), Ok(Done::AlreadyRunning(100)), "then a no-op");
    assert!(restart(&sys, N).is_ok(), "and a restart is allowed again");
    std::fs::remove_dir_all(&home).ok();
}

/// Reviewer P1-2: the protection is a fact about the MANAGER, not the
/// file. If the reload does not make `process` effective — a drop-in
/// forcing another mode, a reload error, an older systemd — the running
/// instance is left alone and the error says so; and a file that says
/// `process` while the manager has not loaded it is not "protected".
#[test]
fn protection_must_be_in_effect_before_anything_stops() {
    let home = scratch("ineffect");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    let file = sys.file(N);
    let text = std::fs::read_to_string(&file).unwrap();
    let old = text.replace(&format!("KillMode={KILL_MODE}\n"), "");
    // (a) A drop-in pins control-group: the reload "succeeds" but the
    // manager still reports control-group. Modelled as a manager that does
    // not follow the file.
    std::fs::write(&file, &old).unwrap();
    *f.kill_mode.borrow_mut() = None;
    f.fail.borrow_mut().push("daemon-reload");
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("daemon-reload failed"), "{e}");
    assert_eq!(*f.pid.borrow(), Some(100), "the old instance still runs");
    assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart")), "nothing stopped");
    f.fail.borrow_mut().clear();
    // (b) File says process, manager has not loaded it: NOT protected.
    std::fs::write(&file, &text).unwrap();
    *f.kill_mode.borrow_mut() = Some("control-group".into());
    assert!(protection_warning(&sys, N).is_some(), "the file is not evidence; the manager is");
    assert!(restart(&sys, N).is_err());
    // (c) Not running: the file is what will be loaded, so the file is read.
    *f.pid.borrow_mut() = None; *f.loaded.borrow_mut() = false; *f.verdict.borrow_mut() = Verdict::None;
    assert_eq!(protection_warning(&sys, N), None, "a stopped unit with the line will start protected");
    std::fs::write(&file, &old).unwrap();
    assert!(protection_warning(&sys, N).is_some());
    assert!(sys.stop_allowed(N).is_ok(), "nothing runs: nothing to kill");
    std::fs::remove_dir_all(&home).ok();
}

/// Board #438: a child's OOM kill inside the unit's cgroup must not stop the
/// gateway. Pinned on the rendered text (the cgroup kill itself cannot be
/// staged in a test), and the key stays in tmm's strict grammar.
#[test]
fn the_rendered_unit_survives_a_child_oom_kill() {
    let text = render_systemd(&spec_with("/t/tmm", "/h/.config")).unwrap();
    let service = text.split("[Service]").nth(1).unwrap().split("[Install]").next().unwrap();
    assert!(service.contains("\nOOMPolicy=continue\n"), "OOMPolicy=continue, in [Service]:\n{text}");
    assert_eq!(service.matches("OOMPolicy=").count(), 1);
    assert_eq!(unit_oom_policy(&text).as_deref(), Some(OOM_POLICY));
    assert!(service.contains("\nKillMode=process\n"), "and the #350 line it completes stays");
    assert_eq!(unit_identity(&text).unwrap(), Identity { exe: "/t/tmm".into(), config_home: "/h/.config".into() }, "still ours by the strict grammar");
    // A launchd job has no such key: nothing supervises memory per job there.
    assert!(!render_plist(&spec_with("/t/tmm", "/h/.config")).unwrap().contains("OOMPolicy"));
    let w = oom_policy_warning(N, None);
    assert!(w.contains("stop") && w.contains("tmm gateway install") && w.contains("daemon-reload"), "{w}");
    assert!(oom_policy_warning(N, Some("kill")).contains("OOMPolicy=kill in effect"));
}

/// Board #438 (the incident: the unit on this host had KillMode but no
/// OOMPolicy): a unit of ours that lacks the line is ours, `status` warns from
/// the MANAGER's value, and `install` adds it IN PLACE (write, daemon-reload,
/// read back) with no stop and no restart. A unit from before #350 gains both.
#[test]
fn a_unit_without_oompolicy_gains_it_in_place_without_a_restart() {
    let home = scratch("oom");
    let (sys, f) = fake(&home, false);
    assert_eq!(install(&sys, N, false), Ok(Done::Installed(100)));
    assert_eq!(oom_warning(&sys, N), None, "a fresh unit is covered");
    assert_eq!(sys.effective_oom_policy(N), OomRead::Policy("continue".into()));
    let file = sys.file(N);
    let text = std::fs::read_to_string(&file).unwrap();
    for (label, old) in [
        ("a #350 unit (KillMode, no OOMPolicy)", text.replace(&format!("OOMPolicy={OOM_POLICY}\n"), "")),
        ("a pre-#350 unit (neither)", text.replace(&format!("OOMPolicy={OOM_POLICY}\n"), "").replace(&format!("KillMode={KILL_MODE}\n"), "")),
    ] {
        std::fs::write(&file, &old).unwrap();
        *f.oom_policy.borrow_mut() = None;
        *f.kill_mode.borrow_mut() = if old.contains("KillMode=") { Some("process".into()) } else { None };
        assert!(matches!(read_on_disk(&file, N, &sys.me, false), OnDisk::Ours { .. }), "{label}: still ours");
        assert_eq!(plan(&read_on_disk(&file, N, &sys.me, false), &render_systemd(&sys.spec(N)).unwrap()), Plan::Protect, "{label}");
        let w = oom_warning(&sys, N).unwrap_or_else(|| panic!("{label}: status warns"));
        assert!(w.contains("no OOMPolicy") || w.contains("OOMPolicy=stop"), "{label}: {w}");
        // The restart gate is KillMode's alone; OOMPolicy does not block a stop.
        assert_eq!(restart(&sys, N).is_ok(), old.contains("KillMode="), "{label}: restart follows KillMode only");
        *f.calls.borrow_mut() = Vec::new();
        assert_eq!(install(&sys, N, false), Ok(Done::Protected(f.pid.borrow().unwrap())), "{label}: same pid, nothing restarted");
        let calls = f.calls.borrow().clone();
        assert!(calls.iter().any(|c| c.contains("daemon-reload")), "{label}: {calls:?}");
        assert!(!calls.iter().any(|c| c.contains("disable") || c.contains("enable") || c.contains("restart")), "{label}: no stop, no start: {calls:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "{label}: the covered text is on disk");
        assert_eq!(sys.effective_oom_policy(N), OomRead::Policy("continue".into()), "{label}: and in effect");
        assert_eq!(oom_warning(&sys, N), None);
        assert!(matches!(install(&sys, N, false), Ok(Done::AlreadyRunning(_))), "{label}: then a no-op");
    }
    std::fs::remove_dir_all(&home).ok();
}

/// Board #438: the in-place upgrade of an OLD unit is judged by the manager too. A
/// drop-in that pins `stop` makes the upgrade an error that names it, with nothing
/// stopped (and the new text left for the next install); a manager that is silent
/// about the property is let through. `Plan::Protect` is never the answer to a unit
/// that already equals the rendered text.
#[test]
fn upgrading_an_old_unit_reads_the_policy_back() {
    let home = scratch("oomold");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    let file = sys.file(N);
    let rendered = render_systemd(&sys.spec(N)).unwrap();
    assert!(!only_protections_differ(rendered.as_bytes(), &rendered), "equal bytes are a Keep, not a Protect");
    let old = rendered.replace(&format!("OOMPolicy={OOM_POLICY}\n"), "");
    assert!(only_protections_differ(old.as_bytes(), &rendered));
    let no_stop = |f: &Fake| !f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart"));
    // (a) a drop-in pins stop: the reload cannot change it.
    std::fs::write(&file, &old).unwrap();
    *f.oom_policy.borrow_mut() = None;
    *f.drop_in_oom_policy.borrow_mut() = Some("stop".into());
    f.calls.borrow_mut().clear();
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("drop-in") && e.contains("nothing was stopped"), "{e}");
    assert!(no_stop(&f), "{:?}", f.calls.borrow());
    assert_eq!(*f.pid.borrow(), Some(100));
    // (b) a modern manager that cannot be read back: the new text stays, nothing is
    // stopped, and the install does NOT claim protection.
    *f.drop_in_oom_policy.borrow_mut() = None;
    std::fs::write(&file, &old).unwrap();
    f.fail.borrow_mut().push("--property=OOMPolicy");
    f.calls.borrow_mut().clear();
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("NOT known to be in effect") && e.contains("nothing was stopped"), "{e}");
    assert!(no_stop(&f), "{:?}", f.calls.borrow());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), rendered, "the file is complete, so a retry finishes");
    // ... and the retry, once it can be read, finishes with the claim.
    f.fail.borrow_mut().clear();
    *f.oom_policy.borrow_mut() = None;
    assert_eq!(install(&sys, N, false), Ok(Done::Protected(100)));
    // (c) a manager whose own successful answer has no such property (it predates it):
    // KillMode is protected, the result says there is no OOM protection to claim.
    std::fs::write(&file, &old).unwrap();
    *f.oom_line.borrow_mut() = Some(String::new());
    f.calls.borrow_mut().clear();
    assert_eq!(install(&sys, N, false), Ok(Done::ProtectedWithoutOom(100)));
    assert!(no_stop(&f), "{:?}", f.calls.borrow());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), rendered);
    std::fs::remove_dir_all(&home).ok();
}

/// Board #438: like KillMode, the policy is a fact about the MANAGER. A file that
/// says `continue` while the manager still runs `stop` (not yet reloaded, or a
/// drop-in) is reported; install reloads, and a drop-in that still wins is an
/// ERROR that names it, with nothing stopped. A stopped unit is judged by its file.
#[test]
fn oompolicy_is_judged_by_the_manager_and_a_drop_in_is_named() {
    let home = scratch("oomeff");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    // (a) the file is right, the manager has not loaded it: not covered, and install finishes the job.
    *f.oom_policy.borrow_mut() = Some("stop".into());
    assert!(oom_warning(&sys, N).is_some(), "the file is not evidence; the manager is");
    assert_eq!(install(&sys, N, false), Ok(Done::Protected(100)), "a reload, no restart");
    assert_eq!(oom_warning(&sys, N), None);
    // `status` shows the policy as the manager reports it, not only a warning when it is wrong.
    assert_eq!(oom_view(&sys, N).unwrap().shown, "OOMPolicy=continue (manager)");
    // (b) a drop-in pins stop: the reload cannot change it, so install says where to look and stops nothing.
    *f.drop_in_oom_policy.borrow_mut() = Some("stop".into());
    assert!(oom_warning(&sys, N).unwrap().contains("OOMPolicy=stop in effect"));
    *f.calls.borrow_mut() = Vec::new();
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("drop-in") && e.contains("nothing was stopped"), "{e}");
    assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart")), "{:?}", f.calls.borrow());
    assert_eq!(*f.pid.borrow(), Some(100));
    // (c) a MODERN manager (252) that cannot be read — a failed query, or no value in its
    // answer — is UNKNOWN, never "covered": status says so, a plain install reloads, finds
    // it still unreadable and refuses to call the unit protected (nothing stopped).
    *f.drop_in_oom_policy.borrow_mut() = None;
    for (label, how) in [("a failed query", 0), ("an empty value", 1)] {
        if how == 0 { f.fail.borrow_mut().push("--property=OOMPolicy"); } else { *f.oom_line.borrow_mut() = Some("OOMPolicy=".into()); }
        assert!(matches!(sys.effective_oom_policy(N), OomRead::Unknown(_)), "{label}: {:?}", sys.effective_oom_policy(N));
        let w = oom_warning(&sys, N).unwrap_or_else(|| panic!("{label}: status says it does not know"));
        assert!(w.contains("unknown") && w.contains("NOT known"), "{label}: {w}");
        assert!(oom_view(&sys, N).unwrap().shown.starts_with("unknown ("), "{label}: status says unknown, with the reason");
        *f.calls.borrow_mut() = Vec::new();
        let e = install(&sys, N, false).unwrap_err();
        assert!(e.contains("NOT known to be in effect") && e.contains("nothing was stopped"), "{label}: {e}");
        assert!(f.calls.borrow().iter().any(|c| c.contains("daemon-reload")), "{label}: it reloaded first");
        assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart")), "{label}: {:?}", f.calls.borrow());
        f.fail.borrow_mut().clear();
        *f.oom_line.borrow_mut() = None;
    }
    // (c2) a manager whose own SUCCESSFUL answer has no such property is Unsupported: not
    // warned about, not refused; the install is a no-op, and the upgrade says what it lacks.
    // (The `systemctl` client's version proves nothing about the running manager.)
    *f.oom_line.borrow_mut() = Some(String::new());
    assert!(matches!(sys.effective_oom_policy(N), OomRead::Unsupported(_)));
    assert_eq!(oom_warning(&sys, N), None);
    assert!(oom_view(&sys, N).unwrap().shown.starts_with("not available (the running manager's answer has no OOMPolicy"));
    assert!(matches!(install(&sys, N, false), Ok(Done::AlreadyRunning(_))));
    // ... and when KillMode is the part that needed the reload, the claim stays honest.
    *f.kill_mode.borrow_mut() = Some("control-group".into());
    assert_eq!(install(&sys, N, false), Ok(Done::ProtectedWithoutOom(100)));
    // The client's version is never asked: the same silence with a failing `--version` is the same answer.
    f.fail.borrow_mut().push("--version");
    assert!(matches!(sys.effective_oom_policy(N), OomRead::Unsupported(_)));
    assert!(!f.calls.borrow().iter().any(|c| c.contains("--version")), "no version query");
    f.fail.borrow_mut().clear();
    *f.oom_line.borrow_mut() = None;
    // (d) not running: the file is what will be loaded, so the file is read.
    *f.pid.borrow_mut() = None; *f.loaded.borrow_mut() = false; *f.verdict.borrow_mut() = Verdict::None;
    assert_eq!(oom_warning(&sys, N), None, "a stopped unit with the line will start covered");
    assert_eq!(oom_view(&sys, N).unwrap().shown, "OOMPolicy=continue (unit file; not running)");
    let file = sys.file(N);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace(&format!("OOMPolicy={OOM_POLICY}\n"), "")).unwrap();
    assert!(oom_warning(&sys, N).is_some());
    std::fs::remove_dir_all(&home).ok();
}

/// Reviewer P1-R1: "could not tell whether it runs" is not "nothing to
/// kill". A failed state query, a missing field, an unparseable pid, or
/// a transitional state with a live pid — none of them lets a stop
/// through, on restart, uninstall or an Update; status says unknown
/// rather than falling back to the file.
#[test]
fn an_unknown_run_state_never_lets_a_stop_through() {
    let home = scratch("unknown");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    // The manager is at control-group (the live situation on this host).
    *f.kill_mode.borrow_mut() = Some("control-group".into());
    let no_stop = |f: &Fake| !f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart"));
    for (label, answer) in [
        ("missing MainPID", "ActiveState=active\n"),
        ("unparseable pid", "ActiveState=active\nMainPID=abc\n"),
        ("transitional with a pid", "ActiveState=deactivating\nMainPID=4242\n"),
        ("transitional without a pid", "ActiveState=activating\nMainPID=0\n"),
    ] {
        *f.state_answer.borrow_mut() = Some(answer.into());
        f.calls.borrow_mut().clear();
        assert!(matches!(sys.run_state(N), RunState::Running(_) | RunState::Unknown(_)), "{label}: {:?}", sys.run_state(N));
        assert!(sys.stop_allowed(N).is_err(), "{label}: the gate must refuse");
        assert!(restart(&sys, N).is_err(), "{label}: restart refused");
        assert!(uninstall(&sys, N).is_err(), "{label}: uninstall refused");
        assert!(no_stop(&f), "{label}: nothing stopped: {:?}", f.calls.borrow());
        let w = protection_warning(&sys, N).expect("status warns rather than trusting the file");
        assert!(!w.is_empty());
    }
    // The state query itself fails.
    *f.state_answer.borrow_mut() = None;
    f.fail.borrow_mut().push("ActiveState,MainPID");
    f.calls.borrow_mut().clear();
    assert!(matches!(sys.run_state(N), RunState::Unknown(_)));
    let e = restart(&sys, N).unwrap_err();
    assert!(e.contains("cannot tell whether it runs"), "{e}");
    assert!(uninstall(&sys, N).is_err());
    let sys_upd = Sys { path_env: "/new/path".into(), ..sys };
    let e = install(&sys_upd, N, false).unwrap_err();
    assert!(e.contains("cannot tell whether") && e.contains("nothing was changed"), "an Update cannot stop what it cannot see: {e}");
    let sys = sys_upd;
    assert!(no_stop(&f), "{:?}", f.calls.borrow());
    assert!(protection_warning(&sys, N).unwrap().contains("cannot tell"));
    // Only an explicit stopped answer frees the gate.
    f.fail.borrow_mut().clear();
    *f.state_answer.borrow_mut() = Some("ActiveState=inactive\nMainPID=0\n".into());
    assert_eq!(sys.run_state(N), RunState::Stopped);
    assert!(sys.stop_allowed(N).is_ok());
    std::fs::remove_dir_all(&home).ok();
}

/// Reviewer P1-R2: a first install that wrote the file but failed at
/// daemon-reload leaves file=process, manager=control-group. The NEXT
/// plain `install` must finish the job — reload, confirm, Protected —
/// with no hand edit and no stop; and a Keep whose manager is not at
/// process is never a quiet AlreadyRunning.
#[test]
fn a_half_applied_protection_is_finished_by_the_next_install() {
    let home = scratch("halfway");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    let file = sys.file(N);
    let text = std::fs::read_to_string(&file).unwrap();
    let old = text.replace(&format!("KillMode={KILL_MODE}\n"), "");
    std::fs::write(&file, &old).unwrap();
    *f.kill_mode.borrow_mut() = None;
    // Round 1: write succeeds, reload fails. Zero stops; the file is left
    // as the new text ON PURPOSE (that is what round 2 recovers from).
    f.fail.borrow_mut().push("daemon-reload");
    f.calls.borrow_mut().clear();
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("has not loaded it") && e.contains("install") , "{e}");
    assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart")), "{:?}", f.calls.borrow());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "file is the new text");
    assert_eq!(sys.effective_kill_mode(N).as_deref(), Some("control-group"), "manager unchanged");
    assert!(protection_warning(&sys, N).is_some(), "status does not call this protected");
    // Round 2: the manager works again; the same command, no edits.
    f.fail.borrow_mut().clear();
    f.calls.borrow_mut().clear();
    assert_eq!(install(&sys, N, false), Ok(Done::Protected(100)), "finished, same pid");
    assert!(f.calls.borrow().iter().any(|c| c.contains("daemon-reload")));
    assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("enable") || c.contains("restart")), "{:?}", f.calls.borrow());
    assert_eq!(sys.effective_kill_mode(N).as_deref(), Some("process"));
    assert_eq!(protection_warning(&sys, N), None);
    assert_eq!(install(&sys, N, false), Ok(Done::AlreadyRunning(100)), "now a true no-op");
    std::fs::remove_dir_all(&home).ok();
}

/// The Keep case where a drop-in holds the manager at control-group: the
/// file is ours and complete, `daemon-reload` SUCCEEDS, and the manager
/// still reports control-group. The gate must refuse and the error must
/// name the drop-in — never AlreadyRunning. The fake's drop-in is a
/// sticky effective value that survives a reload, which is what a drop-in
/// does. (The reload-ERROR shape is the separate half-applied test.)
#[test]
fn a_drop_in_that_pins_control_group_is_refused_not_kept() {
    let home = scratch("dropin");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    *f.drop_in_kill_mode.borrow_mut() = Some("control-group".into());
    assert_eq!(sys.effective_kill_mode(N).as_deref(), Some("control-group"), "the drop-in wins over the file");
    f.calls.borrow_mut().clear();
    let e = install(&sys, N, false).unwrap_err();
    assert!(f.calls.borrow().iter().any(|c| c.contains("daemon-reload")), "a reload was tried: {:?}", f.calls.borrow());
    assert!(e.contains("drop-in") && e.contains("nothing was stopped"), "{e}");
    assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart")), "{:?}", f.calls.borrow());
    assert!(protection_warning(&sys, N).unwrap().contains("control-group"), "status still warns");
    assert!(restart(&sys, N).is_err(), "and the release path still refuses");
    assert!(uninstall(&sys, N).is_err());
    // Removing the drop-in (the documented fix): the manager's loaded
    // value is process again, so the next install is a true no-op and the
    // release path opens — with no stop anywhere.
    *f.drop_in_kill_mode.borrow_mut() = None;
    f.calls.borrow_mut().clear();
    assert_eq!(install(&sys, N, false), Ok(Done::AlreadyRunning(100)));
    assert!(!f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("restart")));
    assert!(restart(&sys, N).is_ok());
    std::fs::remove_dir_all(&home).ok();
}

/// Reviewer P1-1: a PATH change on an old unit is an Update, and an
/// Update stops the running instance — so it too must establish the
/// protection first. The stop happens only after the manager confirms
/// `process`; a unit with an explicit control-group/mixed is refused the
/// same way.
#[test]
fn an_update_of_an_unprotected_running_unit_protects_before_it_stops() {
    let home = scratch("updold");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    let file = sys.file(N);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace(&format!("KillMode={KILL_MODE}\n"), "")).unwrap();
    *f.kill_mode.borrow_mut() = None;
    let sys2 = Sys { path_env: "/new/path".into(), ..sys };
    assert_eq!(plan(&read_on_disk(&file, N, &sys2.me, false), &render_systemd(&sys2.spec(N)).unwrap()), Plan::Update);
    f.calls.borrow_mut().clear();
    let Ok(Done::Updated(_)) = install(&sys2, N, false) else { panic!("updated") };
    let calls = f.calls.borrow().clone();
    let reload = calls.iter().position(|c| c.contains("daemon-reload")).expect("reload happened");
    let stop = calls.iter().position(|c| c.contains("disable")).expect("then the stop");
    assert!(reload < stop, "protection was loaded BEFORE the stop: {calls:?}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("/new/path"));
    // The manager's effective value is what the boundary reads, whatever
    // the file says: mixed kills the cgroup on SIGKILL and is refused;
    // none spares the children but can never end a wedged gateway and is
    // refused too, with its own reason; an unknown value is unsafe.
    *f.kill_mode.borrow_mut() = Some("mixed".into());
    assert!(restart(&sys2, N).unwrap_err().contains("KillMode=mixed"));
    *f.kill_mode.borrow_mut() = Some("none".into());
    let e = restart(&sys2, N).unwrap_err();
    assert!(e.contains("KillMode=none") && e.contains("wedged"), "{e}");
    *f.kill_mode.borrow_mut() = Some("future-mode".into());
    assert!(restart(&sys2, N).unwrap_err().contains("does not know"));
    *f.kill_mode.borrow_mut() = Some("process".into());
    assert!(restart(&sys2, N).is_ok(), "only process passes");
    std::fs::remove_dir_all(&home).ok();
}

/// `Protect` is only the missing-KillMode difference. Any other change
/// (a new PATH, a moved tmm) is the ordinary `Update` — whose restart
/// was always part of changing the unit — even when KillMode is missing
/// too, so an old unit that also needs updating takes the Update path.
#[test]
fn protect_is_exactly_the_missing_kill_mode_and_nothing_else() {
    let spec = spec_with("/t/tmm", "/h/.config");
    let rendered = render_systemd(&spec).unwrap();
    let line = format!("KillMode={KILL_MODE}\n");
    let me = spec.id.clone();
    let ours = |text: &str| OnDisk::Ours { bytes: text.as_bytes().to_vec() };
    assert_eq!(plan(&ours(&rendered), &rendered), Plan::Keep);
    assert_eq!(plan(&ours(&rendered.replacen(&line, "", 1)), &rendered), Plan::Protect);
    let other_path = render_systemd(&Spec { path_env: "/other".into(), ..spec.clone() }).unwrap();
    assert_eq!(plan(&ours(&other_path), &rendered), Plan::Update, "a different PATH is an update");
    assert_eq!(plan(&ours(&other_path.replacen(&line, "", 1)), &rendered), Plan::Update, "old AND different: an update");
    assert_eq!(plan(&ours(&rendered.replace("KillMode=process", "KillMode=none")), &rendered), Plan::Update, "a wrong value is an update, not a protect");
    let _ = me;
}

#[test]
fn a_service_that_exits_or_never_answers_is_a_failed_install() {
    let home = scratch("notready");
    let (sys, f) = fake(&home, false);
    // It starts, but the probe never says Ours (e.g. it exited on a held port).
    f.fail.borrow_mut().push("never");
    let sys = Sys { probe: Box::new(|| Verdict::None), ..sys };
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("not answering"), "{e}");
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn a_held_port_refuses_before_writing_anything() {
    let home = scratch("held");
    let (sys, f) = fake(&home, false);
    *f.verdict.borrow_mut() = Verdict::Occupied("another gateway".into());
    assert!(install(&sys, N, false).unwrap_err().contains("held"));
    assert!(!sys.file(N).exists(), "nothing written");
    *f.verdict.borrow_mut() = Verdict::Ours { machine_id: "m".into(), url: "ws://x".into(), build: None, lockout: None, listen: None , keys: None };
    assert!(install(&sys, N, false).unwrap_err().contains("outside this service"), "a foreground gateway would mask a dead service");
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn a_failed_stop_aborts_before_the_file_changes() {
    let home = scratch("stopfail");
    let (sys, f) = fake(&home, false);
    install(&sys, N, false).unwrap();
    let before = std::fs::read(sys.file(N)).unwrap();
    let sys = Sys { path_env: "/new/path".into(), ..sys }; // an Update
    f.fail.borrow_mut().push("disable");
    let e = install(&sys, N, false).unwrap_err();
    assert!(e.contains("could not stop"), "{e}");
    // Since board #350 an Update writes and LOADS the new text before it
    // stops (so the stop runs under KillMode=process). A stop that then
    // fails leaves the new text in place on purpose: the old instance
    // still runs, with the safer KillMode, and the next `install` finishes
    // the job. The file is therefore the NEW text, and the old instance
    // is untouched.
    let now = std::fs::read(sys.file(N)).unwrap();
    assert_ne!(now, before, "the new text was written before the stop");
    assert!(String::from_utf8_lossy(&now).contains("/new/path"));
    assert_eq!(*f.pid.borrow(), Some(100), "the old instance still runs");
    assert!(e.contains("tmm gateway restart") && e.contains("start-time environment"), "the message names the real way to apply the text: {e}");
    let e = uninstall(&sys, N).unwrap_err();
    assert!(e.contains("could not stop") && sys.file(N).exists(), "uninstall keeps the file when the stop fails");
    // And once the stop works again, a second install IS a no-op — which
    // is why the message must not promise that `install` finishes an
    // Update; `restart` is what applies the loaded text.
    f.fail.borrow_mut().clear();
    assert!(matches!(install(&sys, N, false), Ok(Done::AlreadyRunning(_))));
    assert!(restart(&sys, N).is_ok());
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn a_failed_load_is_an_error_not_an_install() {
    let home = scratch("loadfail");
    let (sys, f) = fake(&home, false);
    f.fail.borrow_mut().push("enable");
    assert!(install(&sys, N, false).unwrap_err().contains("enable failed"));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn replace_backs_up_restores_on_failure_and_reports_a_failed_restore() {
    let home = scratch("replace");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let old = "<plist><dict><key>Label</key><string>cc.voka.tmux-mobile</string><key>ProgramArguments</key><array><string>/old/server</string></array></dict></plist>";
    std::fs::write(&file, old).unwrap();
    assert!(install(&sys, LABEL, false).unwrap_err().contains("--replace"), "not ours: refused without --replace");
    // Success: ours runs, the old file is backed up.
    let done = install(&sys, LABEL, true).unwrap();
    let Done::Replaced { backup, .. } = &done else { panic!("{done:?}") };
    assert_eq!(std::fs::read_to_string(backup).unwrap(), old);
    // Two backups in one second do not collide.
    std::fs::write(&file, old).unwrap();
    *f.pid.borrow_mut() = None; *f.loaded.borrow_mut() = false; *f.verdict.borrow_mut() = Verdict::None;
    let Done::Replaced { backup: b2, .. } = install(&sys, LABEL, true).unwrap() else { panic!() };
    assert_ne!(&b2, backup);
    // Failure: ours never answers → the old file is put back and loaded.
    std::fs::write(&file, old).unwrap();
    *f.pid.borrow_mut() = None; *f.loaded.borrow_mut() = false; *f.verdict.borrow_mut() = Verdict::None;
    let never = Sys { probe: Box::new(|| Verdict::None), ..fake(&home, true).0 };
    let e = install(&never, LABEL, true).unwrap_err();
    // The old one was not running, so only its file is put back.
    assert!(e.contains("previous file was restored"), "{e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old, "the old file is back");
    // Failure, and the restore fails too: both errors, the backup kept.
    let (bad, bf) = fake(&home, true);
    let bad = Sys { probe: Box::new(|| Verdict::None), ..bad };
    std::fs::write(&file, old).unwrap();
    bf.fail.borrow_mut().push("bootstrap");
    let e = install(&bad, LABEL, true).unwrap_err();
    assert!(e.contains("ALSO failed") && e.contains("kept at"), "{e}");
    std::fs::remove_dir_all(&home).ok();
}

const OLD_PLIST: &str = "<plist><dict><key>Label</key><string>cc.voka.tmux-mobile</string><key>ProgramArguments</key><array><string>/old/server</string></array></dict></plist>";
fn ours_answering() -> Verdict { Verdict::Ours { machine_id: "m".into(), url: "ws://x".into(), build: None, lockout: None, listen: None , keys: None } }

/// clawdbjs's case: the #313 hand plist RUNS and is the gateway on the
/// port. --replace backs it up and stops it before the port check.
#[test]
fn replace_migrates_a_running_legacy_service() {
    let home = scratch("legacy");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
    assert!(install(&sys, LABEL, false).unwrap_err().contains("--replace"), "without --replace: refused, untouched");
    assert_eq!(*f.pid.borrow(), Some(50), "the legacy service still runs");
    let Done::Replaced { pid, backup } = install(&sys, LABEL, true).unwrap() else { panic!() };
    assert_eq!(pid, 100, "ours runs (a fresh start after the old one stopped)");
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), OLD_PLIST);
    let calls = f.calls.borrow();
    let stop = calls.iter().position(|c| c.contains("bootout")).unwrap();
    let start = calls.iter().position(|c| c.contains("bootstrap")).unwrap();
    assert!(stop < start, "stopped before ours is loaded: {calls:?}");
    std::fs::remove_dir_all(&home).ok();
}

/// Board #156, clawdbjs 2026-11-17 11:27. MEASURED there: after the old service was stopped the
/// port check refused ("is not a WebSocket server") and the restore put it back. INFERRED, and
/// what this row builds: `launchctl bootout` returned while the old gateway was still exiting,
/// its listener accepting without WebSocket. The replace now waits (bounded) for the stopped
/// process's own pid to go and the port to be free.
#[test]
fn replace_waits_for_the_stopped_service_to_release_the_port() {
    let home = scratch("dying");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
    *f.dying_for.borrow_mut() = 3; // three polls after bootout before pid 50 is gone
    let Done::Replaced { pid, .. } = install(&sys, LABEL, true).unwrap() else { panic!() };
    assert_eq!(pid, 100, "ours runs once the old one let go");
    assert!(f.dying.borrow().is_none(), "the old process was gone before ours was loaded");
    std::fs::remove_dir_all(&home).ok();
}

/// The same wait on an Update of OUR running service (a new PATH or locale, #154): the stop may
/// return while the old instance still exits, and the new one must not be loaded onto its port.
#[test]
fn an_update_of_our_running_service_waits_for_the_old_instance_to_let_go() {
    let home = scratch("update-dying");
    let (sys, f) = fake(&home, true);
    install(&sys, LABEL, false).unwrap();
    let sys = Sys { locale_env: vec![("LANG".into(), "C.UTF-8".into())], ..sys }; // different bytes: an Update
    *f.dying_for.borrow_mut() = 3;
    assert!(matches!(install(&sys, LABEL, false), Ok(Done::Updated(_))));
    assert!(f.dying.borrow().is_none(), "the old instance was gone before the new one was loaded");
    let calls = f.calls.borrow();
    let stop = calls.iter().rposition(|c| c.contains("bootout")).unwrap();
    let start = calls.iter().rposition(|c| c.contains("bootstrap")).unwrap();
    assert!(stop < start);
    std::fs::remove_dir_all(&home).ok();
}

/// A stopped process that never lets go is refused after the bound, named as before, and the
/// old service is put back (today's restore path).
#[test]
fn replace_refuses_after_the_bound_when_the_old_process_never_lets_go() {
    let home = scratch("stuck");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
    *f.dying_for.borrow_mut() = usize::MAX;
    let e = install(&sys, LABEL, true).unwrap_err();
    assert!(e.contains("pid 50") && e.contains("still runs") && e.contains("restored"), "{e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD_PLIST, "the old file is back");
    std::fs::remove_dir_all(&home).ok();
}

/// Board #156 round 1 (validator's HOLD at cd382a08, S1 + F1): the read just before the stop
/// FAILS after the install's first read saw pid 50. A failed read is not "gone": the install keeps
/// watching pid 50, and while it lives the new service is never loaded; at the bound it refuses and
/// the old file is put back.
#[test]
fn a_failed_read_before_the_stop_keeps_watching_the_pid_seen_earlier() {
    for (dying, ok) in [(usize::MAX, false), (3, true)] {
        let home = scratch(&format!("unknown-pid-{ok}"));
        let (sys, f) = fake(&home, true);
        let file = sys.file(LABEL);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, OLD_PLIST).unwrap();
        *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
        *f.dying_for.borrow_mut() = dying;
        f.print_fails.borrow_mut().extend([false, true]); // the first read: pid 50; the next: failed
        let r = install(&sys, LABEL, true);
        let loads_new = f.calls.borrow().iter().filter(|c| c.contains("bootstrap")).count();
        if ok {
            assert!(matches!(r, Ok(Done::Replaced { pid: 100, .. })), "{r:?}");
            assert!(f.dying.borrow().is_none(), "pid 50 was gone before ours was loaded");
        } else {
            let e = r.unwrap_err();
            assert!(e.contains("pid 50") && e.contains("still runs") && e.contains("restored"), "{e}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD_PLIST, "the old file is back");
            assert_eq!(loads_new, 1, "only the restore loaded anything: the new text never ran beside pid 50");
        }
        std::fs::remove_dir_all(&home).ok();
    }
}

/// Round 2 (reviewer note 15, leader's amended ruling): the old state is established BEFORE the
/// stop. A read that fails and then succeeds inside that step is used (here: pid 50, which then
/// lets go): the install goes on.
#[test]
fn an_unreadable_old_state_is_read_again_before_the_stop() {
    let home = scratch("unknown-then-read");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
    *f.dying_for.borrow_mut() = 3;
    f.print_fails.borrow_mut().extend([true, true]); // the first read and the next one fail
    let r = install(&sys, LABEL, true);
    assert!(matches!(r, Ok(Done::Replaced { pid: 100, .. })), "{r:?}");
    assert!(f.dying.borrow().is_none(), "pid 50, read before the stop, was gone before ours was loaded");
    std::fs::remove_dir_all(&home).ok();
}

/// The reviewer's case: no read names the old process before the stop (they all fail); a stop
/// WOULD succeed, the registration would then be absent ("Could not find service") and the old
/// process alive with its listener already closed, so after the stop nothing could tell it from
/// gone. So the install refuses BEFORE unloading: zero stops, zero loads, no backup, the file as
/// it was. (Round 1 read the post-stop absence as gone and loaded ours beside the live process.)
#[test]
fn an_old_state_unreadable_before_the_stop_is_refused_before_anything_is_stopped() {
    let home = scratch("unknown-refused");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
    *f.dying_for.borrow_mut() = usize::MAX; // if it were stopped, it would never exit
    *f.listener_closed.borrow_mut() = true; // and its port would read free
    // The install's first read and every read of the pre-stop observation (2 s: 9 polls) fail.
    f.print_fails.borrow_mut().extend(std::iter::repeat_n(true, 10));
    let e = install(&sys, LABEL, true).unwrap_err();
    assert!(e.contains("could not read whether") && e.contains("nothing was stopped"), "{e}");
    let calls = f.calls.borrow();
    assert_eq!((calls.iter().filter(|c| c.contains("bootout")).count(), calls.iter().filter(|c| c.contains("bootstrap")).count()), (0, 0), "zero stops, zero loads");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD_PLIST);
    assert!(!std::fs::read_dir(file.parent().unwrap()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains(".bak-")), "no backup made");
    drop(calls);
    std::fs::remove_dir_all(&home).ok();
}

/// A successful read BEFORE the stop that says the old service is not loaded: there is no
/// process to wait for, and the install goes on on the port alone.
#[test]
fn a_pre_stop_not_loaded_needs_no_wait_beyond_the_port() {
    let home = scratch("not-loaded");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = false; *f.pid.borrow_mut() = None;
    let r = install(&sys, LABEL, true);
    assert!(matches!(r, Ok(Done::Replaced { pid: 100, .. })), "{r:?}");
    std::fs::remove_dir_all(&home).ok();
}

/// F2: no observation starts past the budget (READY, 10 s of counted sleeps, as `ready()` counts
/// them). The old process lets go at the LAST poll inside it (after 40 sleeps of 250 ms = 10 s):
/// the install goes on. It lets go one poll later (10.25 s): refused with the last reason, and
/// that later poll never ran.
#[test]
fn the_release_wait_never_polls_past_its_budget() {
    for (sleeps, ok) in [(40usize, true), (41, false)] {
        let home = scratch(&format!("bound-{sleeps}"));
        let (sys, f) = fake(&home, true);
        let file = sys.file(LABEL);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, OLD_PLIST).unwrap();
        *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50); *f.verdict.borrow_mut() = ours_answering();
        *f.dying_for.borrow_mut() = sleeps;
        let r = install(&sys, LABEL, true);
        if ok {
            assert!(matches!(r, Ok(Done::Replaced { pid: 100, .. })), "{r:?}");
        } else {
            let e = r.unwrap_err();
            assert!(e.contains("pid 50") && e.contains("still runs after 10 s") && e.contains("restored"), "{e}");
        }
        std::fs::remove_dir_all(&home).ok();
    }
}

/// An unrelated occupant is not the legacy service: after stopping the
/// old one the port is still held, so nothing is written and the old
/// service is put back and runs again.
#[test]
fn replace_with_an_unrelated_occupant_restores_the_legacy_service() {
    let home = scratch("occupant");
    let (sys, f) = fake(&home, true);
    let file = sys.file(LABEL);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, OLD_PLIST).unwrap();
    *f.loaded.borrow_mut() = true; *f.pid.borrow_mut() = Some(50);
    *f.occupant.borrow_mut() = Some(Verdict::Occupied("another program".into()));
    let e = install(&sys, LABEL, true).unwrap_err();
    assert!(e.contains("port is held") && e.contains("after stopping") && e.contains("runs again"), "{e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD_PLIST, "the old file is back");
    assert!(f.pid.borrow().is_some(), "the old service runs again");
    // A held port with nothing of this name: refused before anything is written.
    let (sys2, f2) = fake(&scratch("occupant2"), true);
    *f2.occupant.borrow_mut() = Some(Verdict::Occupied("another program".into()));
    assert!(install(&sys2, LABEL, false).unwrap_err().contains("held") && !sys2.file(LABEL).exists());
    std::fs::remove_dir_all(&home).ok();
}

/// macOS: bootout fails and launchctl print cannot answer either →
/// unknown is NOT "stopped": the files stay as they were.
#[test]
fn mac_an_unqueryable_stop_fails_closed() {
    let home = scratch("macprint");
    let (sys, f) = fake(&home, true);
    install(&sys, LABEL, false).unwrap();
    let before = std::fs::read(sys.file(LABEL)).unwrap();
    f.fail.borrow_mut().extend(["bootout", "print"]);
    let e = uninstall(&sys, LABEL).unwrap_err();
    assert!(e.contains("could not stop") && e.contains("cannot tell"), "{e}");
    assert_eq!(std::fs::read(sys.file(LABEL)).unwrap(), before, "uninstall left the file");
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn an_unreadable_or_foreign_file_is_never_absent() {
    let home = scratch("foreign");
    let (sys, _f) = fake(&home, false);
    let file = sys.file(N);
    std::fs::create_dir_all(&file).unwrap(); // a directory where the file should be: read fails, not NotFound
    assert!(matches!(read_on_disk(&file, N, &sys.me, false), OnDisk::NotOurs(_)));
    assert!(install(&sys, N, false).is_err(), "never Create over something unreadable");
    std::fs::remove_dir_all(&file).unwrap();
    std::fs::write(&file, "[Service]\nExecStart=/usr/bin/node server.js\n").unwrap();
    assert!(uninstall(&sys, N).is_err() && file.exists(), "a hand-written unit is never removed");
    assert!(logs_command(&sys, N, false).is_err(), "logs follow the same identity check");
    // A unit that only LOOKS like ours under a lax unescape: refused, and
    // no native stop is ever issued for it.
    let ours = render_systemd(&sys.spec(N)).unwrap();
    for (what, from, to) in [("\\t in the exe", "\"/opt/tmm\"", "\"/opt/\\tmm\""), ("\\n in the root", ".config\"", ".co\\nfig\"")] {
        let bad = ours.replacen(from, to, 1);
        assert_ne!(bad, ours, "{what}: fixture applied");
        std::fs::write(&file, &bad).unwrap();
        _f.calls.borrow_mut().clear();
        assert!(uninstall(&sys, N).is_err() && file.exists(), "{what}: refused, kept");
        assert!(!_f.calls.borrow().iter().any(|c| c.contains("disable") || c.contains("stop")), "{what}: no stop: {:?}", _f.calls.borrow());
    }
    assert!(install(&sys, "../../evil.service", false).is_err(), "a name cannot leave the service directory");
    std::fs::remove_dir_all(&home).ok();
}
