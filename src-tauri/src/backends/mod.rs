//! Per-backend knowledge for the agents-v2 spawn path (projects/spawn.rs).
//!
//! `shared` holds the backend-neutral launch helpers that used to live in
//! `team::backends_shared` (board #100): per-backend MCP rendering, the
//! launch-script pattern (the 2KB tty lesson) and startup-prompt confirmation.
//! Moved here so the spawn path owns its dependencies and the desktop Team
//! system can be deleted whole (docs/todo.md §A).

pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod dsh;
pub(crate) mod grok;
pub(crate) mod kimi;
pub(crate) mod kiro;
pub(crate) mod omp;
pub(crate) mod pi;
pub(crate) mod pi_telemetry;
/// Backend readiness (board #492): the `backends_check` RPC and the
/// `tmm readiness-probe` helper. Desktop-only, like the probe runner.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod readiness;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod settings;
pub(crate) mod shared;

/// What shows a reset command took effect (board #45), each a fact the CLI
/// itself reports, never a pane paint or a timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEffect {
    /// Its `SessionStart` hook of exactly this `source` (the one the reset
    /// produces), after the command was typed. Another source (a new CLI's
    /// `startup` consumed late, the other reset's) is no evidence of it
    /// (reviewer's 16:04 finding on #45).
    SessionStart(&'static str),
    /// The pane's conversation thread changed from the one before it was typed.
    NewThread,
}

/// How a completed turn ended, as far as its reply tells (board #355).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndQuality {
    /// The reply is real text: the agent said something.
    Said,
    /// The reply is the CLI's own placeholder: the turn said nothing.
    Empty,
    /// No usable reply (none, blank, unreadable): nothing is known either way.
    Unknown,
}

/// What projecting a definition into a home's config came to. Three outcomes
/// that look alike from outside and are not: it was written, it was already
/// right, or the home has no config at all to be right or wrong (never
/// rendered), which is NOT proof that the agent runs the definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveWrite {
    Written,
    AlreadyCurrent,
    NoConfig,
}

/// A slash command the app runs for a backend whose CLI has none (board
/// #411); the backend parses and validates the arguments
/// (`Backend::app_command`), the generic side executes the meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppCommand {
    /// Set the agent definition's model.
    Model(String),
    /// Set the agent definition's reasoning effort.
    Effort(String),
    /// The next turn starts a new conversation.
    NewConversation,
}

/// The kinds of release evidence a backend may have (`Backend::restore_evidence`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreEvidence {
    /// The managed shell's readiness file naming this launch.
    Readiness,
    /// The CLI's `SessionStart` envelope of this launch.
    SessionStart,
    /// The CLI's `SessionStart` envelope of this launch with `source: resume`.
    SessionStartResume,
    /// The CLI's `SessionStart` envelope of this launch naming the very
    /// conversation the restore asked for (board #220: pi reports
    /// `source: startup` either way and opens a NEW conversation on an id it
    /// does not hold, so only the id tells).
    SessionId,
    /// A process of this CLI in the pane terminal's foreground process group
    /// whose own whole argument list resumes the very conversation the
    /// restore asked for (`Backend::argv_resumes`), and the CLI's ready proof
    /// (`startup_confirmation`) on one capture. Board #220, rulings 220-8 to
    /// 220-11: codex, which refuses a resume of an id it does not hold and
    /// exits (measured, version-gated in its file).
    ResumedProcess,
}

/// The closed set of agent CLIs this app can spawn (board #101/#127). An enum
/// rather than a trait object on purpose: the set is closed, and every
/// per-concern method below is an EXHAUSTIVE match with one-line arms into
/// the backend's own file — so adding a backend is adding a variant, and the
/// compiler's error list is exactly the file the new backend must fill
/// (2026-09-07: adding omp missed registry_save; this makes that class of
/// omission a compile error). The `backend` field stays a STRING at rest
/// (state.db, recipes, the wire); `parse` runs once at each boundary
/// (tenet 8: validate at the door).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Kiro,
    Claude,
    Codex,
    Grok,
    Omp,
    Kimi,
    Dsh,
    Pi,
}

/// Where a spawn's first prompt goes — see `Backend::first_prompt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstPrompt {
    /// Appended to the launch command as one quoted positional argument.
    LaunchLine,
    /// Typed into the pane by the startup waiter once the CLI's ready
    /// markers are on screen; the launch line carries no prompt.
    Typed,
}


/// The process half of "this CLI takes typed text now" (board #225, ruling
/// 225-2), per backend: required only where it was OBSERVED on the real CLI,
/// because a rule stricter than the real CLI holds every agent of that
/// backend at every start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputOwner {
    /// A process of the pane terminal's foreground group runs this CLI, by
    /// its program name (`agents::argv_agent`).
    Foreground,
    /// The CLI side's own pid-bound readiness fact (`Backend::input_ready`):
    /// dsh, whose foreground process at its prompt is the managed `zsh -i`.
    ReadyFile,
    /// Not observed yet: the screen half alone decides, as before #225.
    NotYet,
}
/// The two doors every write into an agent's pane takes (board #285, ruling 285-43; `projects::delivery`): DELIVERY,
/// everything `type_text` types (a delivery at once, a steered line, a held batch's flush: chat lines, notices,
/// returned replies, ask answers); VERBATIM, everything `send_into` and `type_verbatim` type (a hub `/command`, a
/// held `/command`, recovery's `continue` line). `Backend::pastes` decides each door's road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteDoor {
    Delivery,
    Verbatim,
}

impl Backend {
    /// Every backend, in the one canonical order (seeds, pickers, caps).
    pub const ALL: [Backend; 8] =
        [Backend::Kiro, Backend::Claude, Backend::Codex, Backend::Grok, Backend::Omp, Backend::Kimi, Backend::Dsh, Backend::Pi];

    /// `ALL` as the string names — kept literally beside it so a `const` can
    /// borrow it (`SPAWNABLE_BACKENDS`); the roundtrip test pins the two in
    /// sync.
    pub const NAMES: [&'static str; 8] = ["kiro", "claude", "codex", "grok", "omp", "kimi", "dsh", "pi"];

    /// The documented fallback where an absent backend means kiro (the
    /// registry dispatch's old inline `unwrap_or("kiro")`).
    pub const DEFAULT: Backend = Backend::Kiro;

    pub fn parse(name: &str) -> Option<Backend> {
        match name.trim() {
            "kiro" => Some(Backend::Kiro),
            "claude" => Some(Backend::Claude),
            "codex" => Some(Backend::Codex),
            "grok" => Some(Backend::Grok),
            "omp" => Some(Backend::Omp),
            "pi" => Some(Backend::Pi),
            "kimi" => Some(Backend::Kimi),
            "dsh" => Some(Backend::Dsh),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Backend::Kiro => "kiro",
            Backend::Claude => "claude",
            Backend::Codex => "codex",
            Backend::Grok => "grok",
            Backend::Omp => "omp",
            Backend::Pi => "pi",
            Backend::Kimi => "kimi",
            Backend::Dsh => "dsh",
        }
    }

    /// One backend as the CLIENT sees it (`backends_list`, board #130): the
    /// name, its avatar and colour-token RESOURCE NAMES, and the effort
    /// levels its editor offers. The two resource names are DERIVED from the
    /// name by convention (`/assets/<name>.svg`, `--backend-<name>`), never
    /// declared per backend — the test below pins that both files exist for
    /// every variant, so adding a backend without its avatar or token is a
    /// failing test, not a lettered fallback on the phone. Efforts ride along
    /// because the client kept a hand mirror of them and it had already
    /// drifted (omp's list existed here and nowhere on the client).
    pub fn describe(self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name(),
            "icon": format!("/assets/{}.svg", self.name()),
            "color": format!("--backend-{}", self.name()),
            "efforts": self.effort_values(),
            "input_modes": self.switches_input_mode(),
            "default_input_mode": self.default_input_mode(),
            "input_mode_toggle": self.live_input_toggle().is_some(),
        })
    }

    /// `describe` over ALL, in the canonical order — the first entry is the
    /// client's default (`DEFAULT` is `ALL[0]`, pinned below).
    pub fn list_json() -> serde_json::Value {
        serde_json::Value::Array(Backend::ALL.iter().map(|b| b.describe()).collect())
    }

    /// The reasoning-effort levels this backend's CLI accepts — a FIXED enum
    /// per backend, measured per CLI, never guessed (each list's provenance
    /// is on the backend file).
    pub fn effort_values(self) -> &'static [&'static str] {
        match self {
            Backend::Kiro => kiro::effort_values(),
            Backend::Claude => claude::effort_values(),
            Backend::Codex => codex::effort_values(),
            Backend::Grok => grok::effort_values(),
            Backend::Omp => omp::effort_values(),
            Backend::Pi => pi::effort_values(),
            Backend::Kimi => kimi::effort_values(),
            Backend::Dsh => dsh::effort_values(),
        }
    }

    /// Whether this backend's definition may choose `queue` | `steer` for a
    /// line typed while it is busy (board #245). True only where BOTH halves
    /// were measured on this host: the switch is a documented config door,
    /// and in queue mode the queued line comes back through the prompt hook
    /// as its own turn (ack + reply edge). Each backend file says why it is or
    /// is not one. A backend that cannot switch runs `queue` semantics or its
    /// CLI's own behaviour, and the editor does not offer the choice.
    /// The slash command `name args` as the APP runs it for this backend
    /// instead of typing it into the pane (board #411): `None` where the CLI
    /// has commands of its own (typed verbatim) or none the app implements;
    /// `Some(Err)` is the command's usage error. Only dsh, whose headless CLI
    /// has no commands and whose definition is the door. Declared in the
    /// backend's own file.
    pub fn app_command(self, name: &str, args: &str) -> Option<Result<AppCommand, String>> {
        match self {
            Backend::Dsh => dsh::app_command(name, args),
            _ => None,
        }
    }

    /// What a sent `/command` is TYPED as, when that is not the line itself:
    /// pi's `/model X` and `/thinking L` (board #312, `pi::typed_command`).
    /// `recipe` is the window's launch recipe.
    pub fn typed_command(self, text: &str, recipe: &serde_json::Value) -> Option<String> {
        match self {
            Backend::Pi => pi::typed_command(text, recipe),
            _ => None,
        }
    }

    /// A syntax rule for a model id that holds even when the CLI cannot be
    /// asked for a list (`model_list` is `NotListed`), checked at the shared
    /// validation door so the editor, `tmm registry save`, a team member and a
    /// command agree. `None` = no extra rule. Declared in the backend's file.
    pub fn model_id_error(self, model: &str) -> Option<String> {
        match self {
            Backend::Dsh => dsh::model_id_error(model),
            _ => None,
        }
    }

    /// The environment variable by which a process outside the agent's pane
    /// holds its home and may still write into it after the window is killed
    /// (board #26). Only omp has one: measured on omp, claude, codex and kimi,
    /// a window kill ended every other process naming the home.
    pub fn home_worker_env(self) -> Option<&'static str> {
        match self {
            Backend::Omp => Some(omp::HOME_WORKER_ENV),
            _ => None,
        }
    }

    /// Whether a RUNNING agent of this backend reads its config again at the
    /// start of every turn, so a saved definition reaches it with no restart
    /// (board #411): dsh, whose turns are fresh processes. Every other CLI
    /// reads its config once, and `refresh_agent` applies a saved model on
    /// restart. Declared in the backend's own file.
    pub fn config_read_every_turn(self) -> bool {
        match self {
            Backend::Dsh => dsh::CONFIG_READ_EVERY_TURN,
            _ => false,
        }
    }

    /// Whether `home` holds this backend's rendered files, even when its launch
    /// recipe cannot be read: a home like that is a home of this backend whose
    /// state is unknown, not a home of none (board #411 review).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn has_rendered_files(self, home: &std::path::Path) -> bool {
        match self {
            Backend::Dsh => dsh::has_rendered_files(home),
            _ => false,
        }
    }

    /// Project a definition's model and effort into a running home, for a
    /// backend that reads them every turn: `Some(Ok(_))` says what became of
    /// the home's config (`LiveWrite`), `Some(Err)` that it could not be
    /// written, `None` that the backend does not read its config every turn.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn write_live_config(self, home: &std::path::Path, def: &crate::projects::store::RegAgent) -> Option<Result<LiveWrite, String>> {
        match self {
            Backend::Dsh => Some(dsh::write_profile_patch(home, def)),
            _ => None,
        }
    }

    /// `/new` for a backend whose conversation the app can leave (dsh): the
    /// next turn starts a fresh one. `true` when there was one to leave.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn new_conversation(self, home: &std::path::Path) -> Result<bool, String> {
        match self {
            Backend::Dsh => dsh::new_conversation(home),
            _ => Err(format!("{} has no app-run /new", self.name())),
        }
    }

    /// The context commands an agent may send to ITSELF with `--when-idle` (board #67): each runs to completion
    /// without a person (no picker, no confirm), measured or read from that CLI's docs, declared in its own file.
    /// Today claude, codex and pi declare some; kiro, omp and kimi none until measured (ruling 67-3); grok none
    /// (not installed, nothing measured); dsh none (its `/new` is app-run and refused while a turn runs, and its
    /// `/compact` cannot run between headless turns, dsh.rs `app_command`).
    pub fn context_commands(self) -> &'static [&'static str] {
        match self {
            Backend::Kiro => kiro::CONTEXT_COMMANDS,
            Backend::Claude => claude::CONTEXT_COMMANDS,
            Backend::Codex => codex::CONTEXT_COMMANDS,
            Backend::Omp => omp::CONTEXT_COMMANDS,
            Backend::Kimi => kimi::CONTEXT_COMMANDS,
            Backend::Pi => pi::CONTEXT_COMMANDS,
            Backend::Grok | Backend::Dsh => &[],
        }
    }

    /// The fact that shows this CLI's reset command `name` took effect, for a
    /// `--when-idle` command (board #45): the lines held behind it wait for
    /// it, never for a timer. `None`: no effect was measured, nothing waits.
    /// Declared per backend, only where it was measured.
    pub fn command_effect(self, name: &str) -> Option<CommandEffect> {
        match self {
            Backend::Claude => claude::command_effect(name),
            Backend::Codex => codex::command_effect(name),
            _ => None,
        }
    }

    /// The conversation thread the pane runs now, for a `NewThread` effect
    /// (board #45): codex's newest thread lock. `None` elsewhere.
    pub fn current_thread(self, home: &std::path::Path) -> Option<String> {
        match self {
            Backend::Codex => codex::current_thread(home),
            _ => None,
        }
    }

    /// The prompt-hook echo of the slash command `name args` on this CLI, or
    /// `None` when it reports none we can match (board #264). One shape per
    /// backend, declared in its own file; `hub_command` records a receipt row
    /// only when there is one.
    pub fn command_echo(self, name: &str, args: &str) -> Option<String> {
        match self {
            Backend::Kiro => kiro::command_echo(name, args),
            Backend::Claude => claude::command_echo(name, args),
            Backend::Codex => codex::command_echo(name, args),
            Backend::Grok => grok::command_echo(name, args),
            Backend::Omp => omp::command_echo(name, args),
            Backend::Pi => None,
            Backend::Kimi => kimi::command_echo(name, args),
            Backend::Dsh => dsh::command_echo(name, args),
        }
    }

    /// Which of this backend's OWN transient-error shapes this reassembled
    /// pane paint block is (auto-continue, `projects/recovery.rs`), by the
    /// name its `recovery_shapes` row carries (board #362), or `None`. Each
    /// backend owns its measured shapes in its own file (board #280): one
    /// CLI's text inside another's pane is never a hit; `None` where none
    /// was measured.
    pub fn transient_shape(self, glued: &str, spaced: &str) -> Option<&'static str> {
        match self {
            Backend::Kiro => kiro::transient_shape(glued, spaced),
            Backend::Claude => claude::transient_shape(glued, spaced),
            // Capture first (board #362 d): no shape is guessed for a CLI
            // whose error paint was never captured on this host.
            _ => None,
        }
    }

    /// Every recovery shape this backend knows (transient ones and the ones
    /// that need a person), each with the CLI version it was MEASURED on
    /// (board #362): a detector tied to a CLI's painted text rots silently
    /// when the CLI repaints (#346, #361), so the version it was last seen on
    /// is part of the shape. Empty where none was measured.
    pub fn recovery_shapes(self) -> &'static [Measured] {
        match self {
            Backend::Kiro => kiro::RECOVERY_SHAPES,
            Backend::Claude => claude::RECOVERY_SHAPES,
            Backend::Codex => codex::RECOVERY_SHAPES,
            _ => &[],
        }
    }

    /// The version this backend's STRUCTURAL ready screen was measured on
    /// (board #225, ruling 225-2 (3)): claude and codex. A rule stricter than
    /// a repainted CLI holds every start, so the drift guard says a newer
    /// installed CLI beside the recovery shapes. `None` where the screen rule
    /// is the marker anywhere (kiro, kimi, dsh) or there is none.
    pub fn ready_screen(self) -> Option<&'static Measured> {
        match self {
            Backend::Claude => Some(&claude::READY_SCREEN),
            Backend::Codex => Some(&codex::READY_SCREEN),
            _ => None,
        }
    }

    /// Every painted shape the drift guard watches: the recovery shapes, then
    /// the ready screen (board #225).
    pub fn drift_shapes(self) -> impl Iterator<Item = &'static Measured> {
        self.recovery_shapes().iter().chain(self.ready_screen())
    }

    /// The NEWEST paint on this backend's screen, when it is one of its
    /// errors that only a person can clear (board #362 c): its shape (also
    /// the agent's status detail: `auth_expired`, `conversation_blocked`) and
    /// the block, de-wrapped. Never continued. Each backend reads its own
    /// screen grammar in its own file; `None` where none was measured.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn person_paint(self, pane: &str) -> Option<(&'static str, String)> {
        match self {
            Backend::Kiro => kiro::person_paint(pane),
            Backend::Codex => codex::person_paint(pane),
            _ => None,
        }
    }

    /// The NEWEST block on this backend's screen by its own measured
    /// grammar, `(glued, spaced)`, or `None` when it cannot tell (no grammar
    /// measured, a turn running, a half-drawn screen). Board #362: a capped
    /// recovery incident ends a turn only while its error is this block.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn newest_block(self, pane: &str) -> Option<(String, String)> {
        match self {
            Backend::Kiro => kiro::newest_block(pane),
            Backend::Codex => codex::newest_block(pane),
            _ => None,
        }
    }

    /// The program whose `--version` names the CLI version a pane of this
    /// backend runs, for the recovery drift guard; `None` where recovery
    /// has no shape to compare (board #362).
    pub fn version_program(self) -> Option<&'static str> {
        match self {
            Backend::Kiro => Some(kiro::VERSION_PROGRAM),
            Backend::Claude => Some(claude::VERSION_PROGRAM),
            Backend::Codex => Some(codex::VERSION_PROGRAM),
            _ => None,
        }
    }

    /// The named key that switches queue/steer in a RUNNING session (#271),
    /// where one was measured; `None` = the mode is fixed at launch (codex's
    /// keymap is a launch-line override) or does not exist.
    pub fn live_input_toggle(self) -> Option<&'static str> {
        match self {
            Backend::Kiro => kiro::LIVE_INPUT_TOGGLE,
            _ => None,
        }
    }

    /// Board #226: move ONE agent of this backend to another of its engines (`tmm agent engine`): `None` when the
    /// backend has one engine; else whether the declaration changed (false: it already runs it), or why it cannot.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn move_engine(self, home: &std::path::Path, name: &str, workspace: &std::path::Path, engine: &str) -> Option<Result<bool, String>> {
        match self {
            Backend::Kiro => Some(kiro::move_engine(home, name, workspace, engine)),
            _ => None,
        }
    }

    /// The mode the pane RUNS now, from its screen (#271); `None` = the screen
    /// does not say (or the backend cannot switch live), and the launch
    /// recipe's start mode stands.
    pub fn live_input_mode(self, pane: &str) -> Option<&'static str> {
        match self {
            Backend::Kiro => kiro::live_input_mode(pane),
            _ => None,
        }
    }

    pub fn switches_input_mode(self) -> bool {
        match self {
            Backend::Kiro => kiro::SWITCHES_INPUT_MODE,
            Backend::Claude => claude::SWITCHES_INPUT_MODE,
            Backend::Codex => codex::SWITCHES_INPUT_MODE,
            Backend::Grok => grok::SWITCHES_INPUT_MODE,
            Backend::Omp => omp::SWITCHES_INPUT_MODE,
            Backend::Pi => pi::SWITCHES_INPUT_MODE,
            Backend::Kimi => kimi::SWITCHES_INPUT_MODE,
            Backend::Dsh => dsh::SWITCHES_INPUT_MODE,
        }
    }

    /// Is `argv`, one process's whole argument list, this CLI resuming
    /// conversation `id` (`RestoreEvidence::ResumedProcess`)? Only codex.
    pub fn argv_resumes(self, argv: &[String], id: &str) -> bool {
        match self {
            Backend::Codex => codex::argv_resumes(argv, id),
            _ => false,
        }
    }

    /// Does the product already predict that this CLI refuses to resume `id`
    /// in `home` (codex's provider mismatch, board #74)? The restore's
    /// `ResumedProcess` proof withholds there (ruling 220-13).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn predicts_refused_resume(self, home: &std::path::Path, id: &str) -> bool {
        match self {
            Backend::Codex => codex::resume_refusal(home, id).is_some(),
            _ => false,
        }
    }

    /// Is a line typed while this CLI's turn runs LOST (board #404)? dsh's
    /// run owns the TTY in raw mode until it exits, so text typed into it
    /// never reaches a turn. Such a backend has no queue|steer choice, yet
    /// delivery still holds for it — a fixed queue the gate honours
    /// (`delivery::input_mode_seen`), never released early by the overdue
    /// rule (which assumes a CLI that queues typed text itself), and a line
    /// typed at rest that has not echoed yet already counts as the open
    /// turn (the run is cold-starting). Every other backend takes typed text
    /// at any time.
    /// What may release a window of this backend that a reboot restore
    /// holds (board #422 round 3): ONLY what was measured to mean "a line
    /// typed now is read as a prompt", stated in the backend's own file with
    /// its version. `None`: held until a person's own prompt of that launch.
    pub fn restore_evidence(self) -> Option<RestoreEvidence> {
        match self {
            Backend::Dsh => dsh::RESTORE_EVIDENCE,
            Backend::Claude => claude::RESTORE_EVIDENCE,
            Backend::Kimi => kimi::RESTORE_EVIDENCE,
            Backend::Pi => pi::RESTORE_EVIDENCE,
            Backend::Codex => codex::restore_evidence(),
            // None measured (board #220): kiro is not measured and has no start
            // hook; omp sends nothing before a prompt and has no ready proof;
            // grok, none. Held until a person's prompt or `tmm agent release`.
            Backend::Kiro | Backend::Grok | Backend::Omp => None,
        }
    }

    /// How this CLI's pane proves its CLI is the one reading the keyboard
    /// (board #225, ruling 225-2): the PROCESS door beside the screen door
    /// (`composer_ready`), declared in the backend's own file with what it
    /// rests on. `projects::foreground::owns_input` is its one reader.
    pub fn input_owner(self) -> InputOwner {
        match self {
            Backend::Kiro => kiro::INPUT_OWNER,
            Backend::Codex => codex::INPUT_OWNER,
            Backend::Claude => claude::INPUT_OWNER,
            Backend::Grok => grok::INPUT_OWNER,
            Backend::Omp => omp::INPUT_OWNER,
            Backend::Pi => pi::INPUT_OWNER,
            Backend::Kimi => kimi::INPUT_OWNER,
            Backend::Dsh => dsh::INPUT_OWNER,
        }
    }

    /// The CLI's own screen says it takes typed text now (board #225): the
    /// ONE screen door every caller asks (`StartupConfirmation::ready`).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn composer_ready(self, screen: &str) -> bool {
        self.startup_confirmation().is_some_and(|c| (c.ready)(screen))
    }

    /// The CLI's first-use dialog and ready furniture, from its own file: a
    /// spawn's waiter reads it through the render, and a restart's ready edge
    /// (board #38) reads it here. `None`: no measured ready screen (grok, omp,
    /// which also do not queue lines behind a turn; omp 18.15.0 has no
    /// startup-only submit handler, unlike pi, board #88).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn startup_confirmation(self) -> Option<shared::StartupConfirmation> {
        match self {
            Backend::Kiro => kiro::startup_confirmation(),
            Backend::Codex => codex::startup_confirmation(),
            Backend::Claude => claude::startup_confirmation(),
            Backend::Kimi => kimi::startup_confirmation(),
            Backend::Dsh => dsh::startup_confirmation(),
            Backend::Pi => pi::startup_confirmation(),
            Backend::Grok | Backend::Omp => None,
        }
    }

    pub fn loses_busy_input(self) -> bool {
        match self {
            Backend::Dsh => dsh::LOSES_BUSY_INPUT,
            _ => false,
        }
    }

    /// What an agent of a backend with `at_opens_picker` is told about the `＠`
    /// it reads (board #436 for kiro; board #36 for omp, codex and kimi): the
    /// one cost of the switch, said where it is paid. `spawn::build_prompt_as`
    /// appends it as the collaboration flow's last bullet, ONE place for every
    /// such backend.
    pub(crate) const AT_TYPED_NOTE: &'static str = "- A `＠` in a message delivered to you stands for `@`: it is typed that way so your CLI's `@` file completion neither changes the line nor keeps it from being sent. Restore `@` when you quote code, and write `@name` yourself when you address someone.";

    /// Does a typed `@` open this CLI's file picker, so the Enter after a
    /// delivered line can select a file instead of submitting it (board
    /// #436)? Then the delivery door types every `@` as `＠`
    /// (`delivery::type_text`). Measured in the backend's own file.
    pub fn at_opens_picker(self) -> bool {
        match self {
            Backend::Kiro => kiro::AT_OPENS_FILE_PICKER,
            Backend::Omp => omp::AT_OPENS_FILE_PICKER,
            Backend::Pi => pi::AT_OPENS_FILE_PICKER,
            Backend::Codex => codex::AT_OPENS_FILE_PICKER,
            Backend::Kimi => kimi::AT_OPENS_FILE_PICKER,
            // Measured NOT to (board #36, claude 2.1.318: a trailing `@reviewer`
            // and `@READ` both submitted unchanged): typed as is.
            Backend::Claude => false,
            // Not measured (not installed on the measuring host, board #36):
            // typed as is.
            Backend::Grok | Backend::Dsh => false,
        }
    }

    /// Does this CLI's prompt hook give back the context field (`[tmm chat <stamp> ctx 47%]`, board #258) exactly as
    /// typed, so the delivery door may type it (`delivery::typed_form`)? Decided POSITIVELY (ruling 258-2 (3)): only
    /// a backend whose real echo of it was measured, in its own file; every other answers no and gets no field,
    /// because a CLI that changed it would leave every line to it `unconfirmed`.
    pub fn echoes_context_field(self) -> bool {
        match self {
            Backend::Codex => codex::ECHOES_CONTEXT_FIELD,
            Backend::Claude => claude::ECHOES_CONTEXT_FIELD,
            Backend::Omp => omp::ECHOES_CONTEXT_FIELD,
            Backend::Pi => pi::ECHOES_CONTEXT_FIELD,
            Backend::Kiro => kiro::ECHOES_CONTEXT_FIELD,
            // dsh: MEASURED (ctx-echo on dsh 0.2.0-rc.2, #281's rerun 6) and left off by ruling 258-7, one backend at a
            // time (agent-status.md § A delivered line carries its agent's own context figure). Not measured: kimi and
            // grok (not installed).
            Backend::Dsh | Backend::Kimi | Backend::Grok => false,
        }
    }

    /// Is one of this backend's pickers open on `screen` (board #436)? Read
    /// once before the Enter of a verbatim `/command` that still carries `@`
    /// (`delivery::send_into`), and, where `picker_holds_delivery`, before
    /// every delivery (#66).
    pub fn picker_open(self, screen: &str) -> bool {
        match self {
            Backend::Kiro => kiro::picker_open(screen),
            Backend::Codex => codex::picker_open(screen),
            Backend::Claude | Backend::Grok | Backend::Omp | Backend::Pi | Backend::Kimi | Backend::Dsh => false,
        }
    }

    /// Does an open picker (`picker_open`) hold this backend's deliveries
    /// until its composer is back (board #66)? codex: a person opens one in
    /// the pane (`/new`, `/model`, `/resume`) and a typed line answers it
    /// (measured on 0.166.0). Not kiro, whose reading is a phrase and was
    /// measured only as a `/command`'s guard, nor pi, not measured for a
    /// delivery: theirs type as before.
    pub fn picker_holds_delivery(self) -> bool {
        matches!(self, Backend::Codex)
    }

    /// Is this backend's ready edge its own SessionStart, never its screen
    /// (board #88)? pi only: it paints its footer before it takes an Enter,
    /// and after a restart into a long session no pre-swap or post-swap paint
    /// is on screen at all; its SessionStart comes after the swap on both
    /// paths (`pi::startup_confirmation`). `delivery::session_start_ready`
    /// releases such a hold.
    pub fn ready_on_session_start(self) -> bool {
        matches!(self, Backend::Pi)
    }

    /// Is a write through `door` PASTED into this CLI (bracketed, `tmux::paste_text`) instead of typed key by key?
    /// THE ONE DEFINITION of the road (board #285, ruling 285-43): pi pastes both doors (board #85: typed keys drive
    /// its completion, and an open list takes the delivery's Enter, `pi::TYPES_BY_PASTE`); codex pastes the DELIVERY
    /// door only (`codex::PASTES_DELIVERIES`: a long one-line delivery typed as keys reached no prompt at its first
    /// Enter, a paste arrived whole); every other backend types both. A line that holds a line end is pasted by the
    /// door whatever this says (`tmux::send_command_counted`), unchanged.
    pub fn pastes(self, door: WriteDoor) -> bool {
        match self {
            Backend::Pi => pi::TYPES_BY_PASTE,
            Backend::Codex => door == WriteDoor::Delivery && codex::PASTES_DELIVERIES,
            Backend::Kiro | Backend::Claude | Backend::Grok | Backend::Omp | Backend::Kimi | Backend::Dsh => false,
        }
    }

    /// Whether `text` written through `door` into this CLI may leave a picker open before its Enter: an `@` where
    /// `@` opens one (#436). Then `delivery::write_observed` reads the screen once. Never for a write this CLI is
    /// PASTED (`pastes`, #85): a paste opens no picker, so there is nothing to read and no Escape to send. In
    /// practice the read is for a verbatim command that holds an `@` (a delivery's `@` is typed as `＠`,
    /// `delivery::typed_form`); pi's typed `/command` once had this guard (#71); its lines are pasted since #85.
    pub fn picker_guard(self, door: WriteDoor, text: &str) -> bool {
        !self.pastes(door) && text.contains('@') && self.at_opens_picker()
    }

    /// For a backend that loses typed text (`loses_busy_input`): is its pane
    /// ready for a typed line now, by the CLI side's own fact (dsh: the managed
    /// shell's ready file, written once ZLE owns the TTY and removed when a
    /// line runs)? `None` for every other backend, whose turn edges answer.
    /// `pane_pid` is the pane's own process (`#{pane_pid}`), the one input
    /// owner a readiness claim may name.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn input_ready(self, home: &std::path::Path, pane_pid: Option<u32>) -> Option<bool> {
        match self {
            Backend::Dsh => Some(dsh::input_ready(home, pane_pid)),
            _ => None,
        }
    }

    /// The input mode a NEW definition on this backend gets when it names
    /// none (board #336): the empty-registry seed, a `registry_save` /
    /// `teams_save` def without `input_mode`, and the Agents editor's new
    /// draft (through `backends_list.default_input_mode`). `queue` wherever
    /// the backend file says nothing; it is always a mode
    /// `models::validate_input_mode` accepts for this backend.
    pub fn default_input_mode(self) -> &'static str {
        match self {
            Backend::Kiro => kiro::DEFAULT_INPUT_MODE,
            _ => "queue",
        }
    }

    /// Where a backend's Stop payload carries no reply text, the backend may
    /// know another source: kiro --v3 reads the session store, the agent's
    /// ISOLATED home first and the global `~/.kiro` only as the legacy
    /// fallback (board #207, order fixed in #376 — a stale global copy of a
    /// live session id shadowed it and four agents' replies never reached
    /// the room); kimi reads the session wire inside `home`, the agent's
    /// managed home resolved by name at the call site (board #224) — `None`
    /// for a window this app did not spawn.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn reply_fallback(
        self,
        payload: &serde_json::Map<String, serde_json::Value>,
        home: Option<&std::path::Path>,
    ) -> Option<String> {
        match self {
            Backend::Kiro => kiro::reply_fallback(payload, home),
            Backend::Kimi => kimi::reply_fallback(payload, home?),
            _ => None,
        }
    }

    /// Is this reply text the CLI's own stand-in for a turn that said nothing
    /// (board #355)? Only kiro-cli v3 writes one; every other backend's reply
    /// is the agent's words or nothing.
    pub fn is_empty_reply(self, text: &str) -> bool {
        match self {
            Backend::Kiro => kiro::is_empty_turn_reply(text),
            _ => false,
        }
    }

    /// What a completed turn's reply says about how the turn ended (board #355).
    /// THREE answers, because "not the placeholder" is not "said something": a
    /// Stop with no body, a blank one, or a session file that could not be read
    /// all arrive here as no usable text, and none of them is evidence that the
    /// agent spoke (review P2-2: reading them as speech reopened the nudge
    /// allowance with nobody having said anything).
    pub fn reply_quality(self, reply: Option<&str>) -> EndQuality {
        match reply {
            Some(text) if self.is_empty_reply(text) => EndQuality::Empty,
            Some(text) if !text.trim().is_empty() => EndQuality::Said,
            _ => EndQuality::Unknown,
        }
    }

    /// The open turn's FAILED end, from the CLI's OWN file, for a backend
    /// that sends no end hook on a failed turn (board #39 slice 2, #52):
    /// `(identity, provider)`, `provider` the redacted text of a failure only
    /// a person can clear, `None` for an ordinary failure. `open` is the
    /// CLI's own id for the open prompt (`telemetry::cli_turn`); only that
    /// turn's end counts. codex reads its rollout's newest `task_complete`.
    /// kiro's managed v2 engine writes no record of a failed turn (measured
    /// on 2.37.1), so it has none.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn failed_end(self, home: &std::path::Path, open: &str) -> Option<(String, Option<String>)> {
        match self {
            Backend::Codex => codex::failed_end(home, open),
            _ => None,
        }
    }

    /// The text of a failed turn end that only a person can clear (board
    /// #39: no credit, a bad key, a request too large), redacted and bounded
    /// (`shared::provider_failure`), read from this backend's own hook
    /// payload. `None` for an ordinary failure and for every other event.
    /// codex and kiro send no end hook on such a failure (AC1); codex's is
    /// read from its own file (`failed_end`).
    pub fn provider_failure(self, payload: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
        match self {
            Backend::Claude => claude::provider_failure(payload),
            Backend::Kimi => kimi::provider_failure(payload),
            Backend::Omp => omp::provider_failure(payload),
            Backend::Pi => omp::provider_failure(payload),
            _ => None,
        }
    }

    /// The kind ("completed"/"failed"/"permission_required"/"input_required")
    /// carried by one hook payload, read with this backend's own key spelling
    /// and screening rules — each arm lives on the backend's file (board
    /// #129). Compiled on every target: the mobile shell consumes the same
    /// inbox envelopes.
    pub fn normalize_kind(
        self,
        payload: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<&'static str, String> {
        match self {
            Backend::Kiro => kiro::normalize_kind(payload),
            Backend::Claude => claude::normalize_kind(payload),
            Backend::Codex => codex::normalize_kind(payload),
            Backend::Grok => grok::normalize_kind(payload),
            Backend::Omp => omp::normalize_kind(payload),
            Backend::Pi => omp::normalize_kind(payload),
            Backend::Kimi => kimi::normalize_kind(payload),
            Backend::Dsh => dsh::normalize_kind(payload),
        }
    }

    /// True when the payload marks the start of a new user turn (resets the
    /// auto-post dedup flag), in this backend's spelling.
    pub fn is_user_prompt_submit(self, payload: &serde_json::Value) -> bool {
        match self {
            Backend::Kiro => kiro::is_user_prompt_submit(payload),
            Backend::Claude => claude::is_user_prompt_submit(payload),
            Backend::Codex => codex::is_user_prompt_submit(payload),
            Backend::Grok => grok::is_user_prompt_submit(payload),
            Backend::Omp => omp::is_user_prompt_submit(payload),
            Backend::Pi => omp::is_user_prompt_submit(payload),
            Backend::Kimi => kimi::is_user_prompt_submit(payload),
            Backend::Dsh => dsh::is_user_prompt_submit(payload),
        }
    }

    /// A prompt this CLI submitted by ITSELF, not typed by anyone (board #13):
    /// `Some(text to show)` when it is one, the ONE definition every place
    /// that classifies a prompt asks. Only Claude has one today: the
    /// `<task-notification>` it submits when a background task finishes.
    pub fn cli_own_prompt(self, prompt: &str) -> Option<String> {
        match self {
            Backend::Claude => claude::task_notification(prompt),
            Backend::Kiro | Backend::Codex | Backend::Grok | Backend::Omp | Backend::Kimi | Backend::Dsh | Backend::Pi => None,
        }
    }

    /// True when a tool event is the CLI's own HOUSEKEEPING rather than the
    /// agent's work — kiro v3's post-turn `memory` auto-capture (board #227).
    /// The consumer records such a call only inside an open turn; outside one
    /// it must not reopen the turn. Only kiro has one today.
    pub fn is_housekeeping_tool(self, payload: &serde_json::Value) -> bool {
        match self {
            Backend::Kiro => kiro::is_housekeeping_tool(payload),
            _ => false,
        }
    }

    /// The child thread id when a hook payload comes from a SUB-AGENT thread
    /// of this window's agent rather than the agent itself (board #169). codex
    /// and omp (board #177) run in-process sub-agents whose hooks fire on the
    /// parent's pane; the other backends never report one.
    pub fn subagent_thread<'a>(self, payload: &'a serde_json::Value) -> Option<&'a str> {
        match self {
            Backend::Codex => codex::subagent_thread(payload),
            Backend::Omp => omp::subagent_thread(payload),
            _ => None,
        }
    }

    /// True for claude's idle reminder — an event that must never read as an
    /// ask (board #75). Only claude has one.
    pub fn is_idle_nudge(self, payload: &serde_json::Value) -> bool {
        match self {
            Backend::Claude => claude::is_idle_nudge(payload),
            _ => false,
        }
    }

    /// The backend's detection/relaunch row for the KNOWN table
    /// (projects/agents.rs assembles it from ALL, board #129).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn known(self) -> crate::projects::agents::KnownAgent {
        match self {
            Backend::Kiro => kiro::known(),
            Backend::Claude => claude::known(),
            Backend::Codex => codex::known(),
            Backend::Grok => grok::known(),
            Backend::Omp => omp::known(),
            Backend::Pi => pi::known(),
            Backend::Kimi => kimi::known(),
            Backend::Dsh => dsh::known(),
        }
    }

    /// The program a launch line starts: the first word of `known().launch`
    /// (`kiro-cli chat` → `kiro-cli`, `dsh web` → `dsh`), what backend
    /// readiness looks for on the managed PATH (board #492).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn launch_program(self) -> &'static str {
        let launch = self.known().launch;
        launch.split_whitespace().next().unwrap_or(launch)
    }

    /// What deciding whether a NEW managed agent of this backend is set up
    /// needs (board #492): read from the user's files the backend's render
    /// carries, or asked in the readiness baseline. Each arm is the
    /// backend's own file.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn set_up_need(self) -> readiness::Need {
        match self {
            Backend::Kiro => readiness::Need::TestOnly,
            Backend::Claude => readiness::Need::ClaudeAuth,
            Backend::Codex => codex::set_up_need(),
            Backend::Grok => grok::set_up_need(),
            Backend::Omp => omp::set_up_need(),
            Backend::Pi => pi::set_up_need(),
            Backend::Kimi => kimi::set_up_need(),
            Backend::Dsh => readiness::Need::env(vec![dsh::KEY_ENV.to_string()]),
        }
    }

    /// What a person does to make this backend usable here (board #202): its
    /// install line as measured, its sign-in, the files and variable names it
    /// reads. Each arm is the backend's own file.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn setup(self) -> readiness::next::Setup {
        match self {
            Backend::Kiro => kiro::setup(),
            Backend::Claude => claude::setup(),
            Backend::Codex => codex::setup(),
            Backend::Grok => grok::setup(),
            Backend::Omp => omp::setup(),
            Backend::Pi => pi::setup(),
            Backend::Kimi => kimi::setup(),
            Backend::Dsh => dsh::setup(),
        }
    }

    /// Render an agent's isolated home from its definition — prompt, backend
    /// config, hooks, launch command (board #128). Each arm is the backend's
    /// own file; `workspace` is read by claude and codex (trust pre-seeding).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render(
        self,
        def: &crate::projects::store::RegAgent,
        window_name: &str,
        home: &std::path::Path,
        workspace: &std::path::Path,
        system_prompt: &str,
        skills: &[crate::projects::skills::ResolvedSkill],
        // The installed kiro-cli's major, read by the caller before any section (board #215, ruling 215-12).
        kiro_major: Option<u64>,
    ) -> Result<crate::projects::spawn::Rendered, String> {
        match self {
            Backend::Kiro => kiro::render_kiro(def, window_name, home, workspace, system_prompt, skills, kiro_major),
            Backend::Claude => claude::render_claude(def, window_name, home, workspace, system_prompt, skills),
            Backend::Codex => codex::render_codex(def, window_name, home, workspace, system_prompt, skills),
            Backend::Grok => grok::render_grok(def, window_name, home, system_prompt, skills),
            Backend::Omp => omp::render_omp(def, window_name, home, system_prompt, skills),
            Backend::Pi => pi::render_pi(def, window_name, home, system_prompt, skills),
            Backend::Kimi => kimi::render_kimi(def, window_name, home, workspace, system_prompt, skills),
            Backend::Dsh => dsh::render_dsh(def, window_name, home, system_prompt, skills),
        }
    }

    /// How a spawn's first prompt (the stamped `--brief`) reaches the CLI.
    /// Five CLIs take it as a trailing positional argument on the launch line;
    /// Kimi Code 2.0.2 has no positional prompt (`kimi <text>` is "unknown
    /// command …" and the pane falls back to the shell — measured live by
    /// claude, board #224) and its `-p` is one-shot non-interactive, so the
    /// brief is TYPED into the pane once the composer is up — the same
    /// delivery primitive every later message uses (tenet 5). dsh's pane is a
    /// shell whose typed line IS the turn (board #404), so its brief is typed
    /// at the prompt the same way.
    pub fn first_prompt(self) -> FirstPrompt {
        match self {
            Backend::Kimi | Backend::Dsh => FirstPrompt::Typed,
            _ => FirstPrompt::LaunchLine,
        }
    }

    /// The backend's resume dialect on one persisted identity command. `home`
    /// is the agent's isolated home and `agent` its window name, which only
    /// kiro reads: its v3 store is that home, and an id the home does not hold
    /// for THIS agent must not be resumed (board #379). omp reads the home
    /// too: an id it does not hold resumes the newest instead (board #177).
    /// The strict exact-resume line for a restore after a reboot (board
    /// #422), built by each backend's own `resume_command` construction:
    /// `Some` only when that construction carries the exact `id` (and, for
    /// omp, its home holds that conversation, board #177).
    pub fn resume_exact(self, cmd: &str, id: &str, home: Option<&std::path::Path>, agent: &str) -> Option<String> {
        match self {
            Backend::Kiro => kiro::resume_exact(cmd, id, home, agent),
            Backend::Claude => claude::resume_exact(cmd, id),
            Backend::Codex => codex::resume_exact(cmd, id),
            Backend::Grok => grok::resume_exact(cmd, id),
            Backend::Omp => omp::resume_exact(cmd, id, home),
            Backend::Pi => pi::resume_exact(cmd, id),
            Backend::Kimi => kimi::resume_exact(cmd, id),
            Backend::Dsh => dsh::resume_exact(cmd, id),
        }
    }

    /// Whether a SAVED launch line may be replayed (board #448 P1-B): a line
    /// an older build wrote with a definition's MCP values on it is never
    /// typed again. Only codex ever carried them (`-c mcp_servers.…`).
    pub fn line_is_private(self, cmd: &str) -> bool {
        match self {
            Backend::Codex => codex::line_is_private(cmd),
            _ => true,
        }
    }

    /// Whether `id` is an exact conversation id for this backend's strict
    /// resume — the shared rule, plus the backend's own reserved selectors.
    pub fn exact_id_ok(self, id: &str) -> bool {
        match self {
            Backend::Dsh => dsh::exact_id_ok(id),
            _ => shared::exact_id_ok(id),
        }
    }

    /// Why a restart of this backend's agent in `home`, recorded on `id`,
    /// starts a fresh conversation instead of resuming it, in words for the
    /// room (board #74), or `None` when it resumes as `resume_command`
    /// builds it: codex refuses a chat on its own terms (a provider switch),
    /// omp one that is not in its home (board #177). The whole clause the
    /// room line carries ("fresh conversation: …"). Declared in the backend's file.
    pub fn resume_notice(self, id: Option<&str>, home: &std::path::Path) -> Option<String> {
        match self {
            Backend::Codex => codex::resume_notice(id, home),
            Backend::Omp => omp::resume_notice(id, home),
            _ => None,
        }
    }

    pub fn resume_command(self, cmd: &str, id: Option<&str>, home: Option<&std::path::Path>, agent: &str) -> String {
        match self {
            Backend::Kiro => kiro::resume_command(cmd, id, home, agent),
            Backend::Claude => claude::resume_command(cmd, id, home),
            Backend::Codex => codex::resume_command(cmd, id, home),
            Backend::Grok => grok::resume_command(cmd, id),
            Backend::Omp => omp::resume_command(cmd, id, home),
            Backend::Pi => pi::resume_command(cmd, id),
            Backend::Kimi => kimi::resume_command(cmd, id),
            Backend::Dsh => dsh::resume_command(cmd, id),
        }
    }

    /// Repair this backend's on-disk surface in a managed home (hooks,
    /// settings, channel keys, recipe backfill). Called only for the backend
    /// the home's recipe records (`refresh_hooks`, board #81); a home with no
    /// recorded backend gets every half, each probing for its own files.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn refresh(
        self,
        home: &std::path::Path,
        window_name: &str,
        workspace: &std::path::Path,
        notifications: &crate::agent_notifications::AgentNotificationHub,
    ) -> Result<bool, String> {
        match self {
            Backend::Kiro => kiro::refresh(home, window_name, workspace, &notifications.helper_command("kiro")),
            Backend::Claude => claude::refresh(home, workspace, &notifications.helper_command("claude")),
            Backend::Codex => codex::refresh(home, &notifications.helper_command("codex")),
            Backend::Grok => grok::refresh(home, &notifications.helper_command("grok")),
            Backend::Omp => omp::refresh(home, &notifications.helper_command("omp")),
            Backend::Pi => pi::refresh(home, &notifications.helper_command("pi")),
            Backend::Kimi => kimi::refresh(home, &notifications.helper_command("kimi")),
            Backend::Dsh => dsh::refresh(home, &notifications.helper_command("dsh")),
        }
    }

    /// Read the CLI's own status furniture from a pane capture — each
    /// backend paints its own dialect, and reading one CLI's screen with
    /// another's grammar yields confident nonsense (agent-status.md).
    /// `agent` anchors kiro's positional status line; the other dialects
    /// ignore it.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn sniff(self, pane: &str, agent: &str) -> crate::projects::vitals::Vitals {
        match self {
            Backend::Kiro => kiro::sniff_kiro(pane, agent),
            Backend::Claude => claude::sniff_claude(pane),
            Backend::Codex => codex::sniff_codex(pane),
            Backend::Grok => grok::sniff_grok(pane),
            Backend::Omp => omp::sniff_omp(pane),
            Backend::Pi => pi::sniff_pi(pane),
            Backend::Kimi => kimi::sniff_kimi(pane),
            Backend::Dsh => dsh::sniff_dsh(pane),
        }
    }

    /// The model ids this host declares for the backend, and whether that
    /// list is the backend's WHOLE catalogue or only suggestions (board #511).
    /// Raw: `projects::models` bounds and caches it. An `Err` says why there
    /// is no list — `NotListed` is a fact (nothing enumerable), the rest are
    /// failures to read one.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn model_list(self) -> Result<(Vec<String>, ModelKind), ModelReason> {
        match self {
            Backend::Kiro => kiro::model_list(),
            Backend::Claude => claude::model_list(),
            Backend::Codex => codex::model_list(),
            Backend::Grok => grok::model_list(),
            Backend::Omp => omp::model_list(),
            Backend::Pi => pi::model_list(),
            Backend::Kimi => kimi::model_list(),
            Backend::Dsh => Err(ModelReason::NotListed),
        }
    }

    /// What a cached model list is keyed on besides the backend (board #70):
    /// the source a list follows when it can change under a running server,
    /// so a changed source is a new list at the next ask. `None`: the cache
    /// period alone decides. Declared in the backend's file.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn model_list_stamp(self) -> Option<String> {
        match self {
            Backend::Codex => codex::model_list_stamp(),
            _ => None,
        }
    }

    /// `model_list` with the stamp of the source it was read from, both from
    /// ONE read (board #70 review R1): what the cache stores a list under.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn model_list_stamped(self) -> (Option<String>, Result<(Vec<String>, ModelKind), ModelReason>) {
        match self {
            Backend::Codex => codex::model_list_stamped(),
            _ => (None, self.model_list()),
        }
    }

    /// The BASELINE default (board #511): what a NEW agent with an empty model
    /// is declared or derived to start on, through the SAME pure parse or
    /// inherit function its renderer uses — never through the discovery
    /// cache, and never feeding a launch. `Ok(None)`: the source was read and
    /// declares none. Says nothing about a project config, environment
    /// overrides, an existing home or a resumed session.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn baseline_model(self) -> Result<Option<String>, ModelReason> {
        match self {
            Backend::Kiro => kiro::baseline_model(),
            Backend::Claude => claude::baseline_model(),
            Backend::Codex => codex::baseline_model(),
            Backend::Grok => grok::baseline_model(),
            Backend::Omp => omp::baseline_model(),
            Backend::Pi => pi::baseline_model(),
            Backend::Kimi => kimi::baseline_model(),
            Backend::Dsh => Ok(Some(dsh::DEFAULT_MODEL.to_string())),
        }
    }
}

/// Whether a backend's model list is its whole catalogue (an id outside it is
/// refused at save) or only what this host declares (board #511).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    Authoritative,
    Suggestions,
}

impl ModelKind {
    pub fn word(self) -> &'static str {
        match self {
            ModelKind::Authoritative => "authoritative",
            ModelKind::Suggestions => "suggestions",
        }
    }
}

/// Why a model list or a baseline default is absent: a fixed word, never the
/// source's text (board #511). `NotListed` and `NotDerivable` are facts, the
/// rest are failures to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelReason {
    NotListed,
    NotDerivable,
    Unreadable,
    Invalid,
    TooLarge,
    Overflow,
    CliFailed,
}

impl ModelReason {
    pub fn word(self) -> &'static str {
        match self {
            ModelReason::NotListed => "not_listed",
            ModelReason::NotDerivable => "not_derivable",
            ModelReason::Unreadable => "unreadable",
            ModelReason::Invalid => "invalid",
            ModelReason::TooLarge => "too_large",
            ModelReason::Overflow => "overflow",
            ModelReason::CliFailed => "cli_failed",
        }
    }

    /// A failure is something a Retry may fix; a fact is not.
    pub fn is_failure(self) -> bool {
        !matches!(self, ModelReason::NotListed | ModelReason::NotDerivable)
    }

    /// `readiness::read_small`'s fixed words, as a reason.
    pub fn of_read(word: &str) -> ModelReason {
        match word {
            "config_too_large" => ModelReason::TooLarge,
            "config_invalid" | "config_not_regular" => ModelReason::Invalid,
            _ => ModelReason::Unreadable,
        }
    }
}

/// dsh's baseline default, for tests outside the backend files.
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
pub(crate) fn dsh_default_model() -> &'static str {
    dsh::DEFAULT_MODEL
}

/// Read a user config file through the readiness reader (1 MiB cap, fixed
/// error words): `Ok(None)` when it is absent.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn read_model_source(path: &std::path::Path) -> Result<Option<String>, ModelReason> {
    readiness::read_small(path).map_err(ModelReason::of_read)
}

/// Lowercase alphanumerics only: the pane wraps the error blob at arbitrary
/// points (and pads with box furniture), so whitespace and punctuation carry
/// no signal.
/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`, hex digits only: the Request ID
/// every measured error paint ends with (kiro, codex).
pub(crate) fn is_uuid(id: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    parts.len() == 5
        && parts.iter().zip([8, 4, 4, 4, 12]).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

pub(crate) fn canonical(line: &str) -> String {
    line.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}


/// One recovery shape and the CLI version it was measured on (board #362).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measured {
    /// The shape's name, as `transient_shape` answers it.
    pub shape: &'static str,
    /// The newest CLI version a real paint of it was captured on.
    pub version: &'static str,
    /// `true` when the capture's version was not recorded and only an upper
    /// bound is known (the two oldest kiro shapes: captured 2026-08-22/26,
    /// before versions were written down; the first version on record on
    /// this host is 2.18.1, 2026-09-03).
    pub at_most: bool,
    /// `true` when the WHOLE screen this shape is painted on is read by a
    /// measured grammar (`Backend::newest_block`), so a transient shape is
    /// continued only while it is the newest block of the capture (board
    /// #473). `false` where that grammar was never measured — kiro's two
    /// ≤ 2.18.1 shapes (no bullet head, the old box composer) and claude's
    /// 5xx — which keep the ungated send they always had.
    pub screen_grammar: bool,
    /// What the shape is called where a person reads it: the reason the
    /// feed's auto-continue row gives (board #473, P-1), e.g. "connection
    /// interrupted". Not part of an incident's identity.
    pub words: &'static str,
}

impl Measured {
    /// `2.28.0`, or `≤ 2.18.1` for an upper bound.
    pub fn label(&self) -> String {
        if self.at_most { format!("≤ {}", self.version) } else { self.version.to_string() }
    }
}

/// The version `shape` of `backend` was measured on (board #362 a).
pub fn measured_version(backend: Backend, shape: &str) -> Option<&'static Measured> {
    backend.recovery_shapes().iter().find(|m| m.shape == shape)
}

/// A STORED line of `home` (in `workspace`) as it is replayed (board #215, ruling 215-12): kiro's is spelled for the
/// kiro its pane runs, the major read HERE, once, before anything else and under no section, and handed to the pure
/// `kiro::replay_line_for`; every other backend's as stored.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn replayed(b: Backend, cmd: &str, home: &std::path::Path, workspace: &std::path::Path) -> String {
    match b {
        Backend::Kiro => kiro::replay_line_for(cmd, kiro::home_major(home, workspace)),
        _ => cmd.to_string(),
    }
}

/// `spawn::relaunch_line`'s choice for a stored line (board #215, ruling 215-8 (S1)): the stored line replayed
/// (`replayed`), then a conversation another backend recorded (`other_conversation`) starts it fresh; otherwise the
/// backend's resume of `session_id` (an empty id is none).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn relaunch_command(backend: &str, cmd: &str, session_id: Option<&str>, home: &std::path::Path, workspace: &std::path::Path, agent: &str, other_conversation: bool) -> String {
    let Some(b) = Backend::parse(backend) else { return cmd.to_string() };
    let cmd = replayed(b, cmd, home, workspace);
    if other_conversation {
        return cmd;
    }
    b.resume_command(&cmd, session_id.filter(|s| !s.is_empty()), Some(home), agent)
}

/// The first dotted number in a `--version` answer: `kiro-cli 2.31.0`,
/// `2.1.288 (Claude Code)`, `codex-cli 0.162.1` → `[2, 31, 0]` … Pure.
pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    text.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',')
        .map(|t| t.trim_start_matches('v'))
        .find(|t| t.contains('.') && t.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())))
        .map(|t| t.split('.').map(|p| p.parse().unwrap_or(0)).collect())
}

/// Is `running` newer than what `m` was measured on? An upper bound counts
/// as its bound: anything after 2.18.1 is unmeasured for `≤ 2.18.1`. Pure.
pub fn newer_than_measured(running: &[u64], m: &Measured) -> bool {
    let Some(measured) = parse_version(m.version) else { return false };
    let n = running.len().max(measured.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..n).map(|i| at(running, i).cmp(&at(&measured, i))).find(|o| o.is_ne()) == Some(std::cmp::Ordering::Greater)
}

#[cfg(test)]
mod tests {
    /// Board #85: pi's deliveries are pasted, because a typed `#` opens its
    /// completion and the open list takes the Enter. No other backend's path
    /// changes (a non-goal of #85).
    /// Board #285 (ruling 285-43): the road of each door, over every backend: pi pastes both, codex the delivery door
    /// only, every other backend neither.
    #[test]
    fn pi_pastes_both_doors_codex_the_delivery_door_only() {
        use crate::backends::{Backend, WriteDoor};
        let pasted = |door| Backend::ALL.iter().filter(|b| b.pastes(door)).map(|b| b.name()).collect::<Vec<_>>();
        assert_eq!((pasted(WriteDoor::Delivery), pasted(WriteDoor::Verbatim)), (vec!["codex", "pi"], vec!["pi"]), "in Backend::ALL's order");
    }

    /// An `@` gets the picker guard wherever `@` opens a picker (#436);
    /// prose and commands without one don't. pi's lines are pasted (#85), so
    /// none of them gets the guard, or its Escape.
    #[test]
    fn an_at_gets_the_picker_guard_and_a_pasted_line_none() {
        use crate::backends::{Backend, WriteDoor::{Delivery, Verbatim}};
        assert!(!Backend::Pi.picker_guard(Verbatim, "/thinking high"));
        assert!(!Backend::Pi.picker_guard(Verbatim, "/goal see @src/x.ts"));
        assert!(!Backend::Codex.picker_guard(Verbatim, "/compact"), "codex's slash menu was not measured to take the Enter");
        assert!(Backend::Kiro.picker_guard(Verbatim, "/goal see @src/x.ts"));
        assert!(!Backend::Pi.picker_guard(Verbatim, "hello"));
        // Board #285 (ruling 285-43): a verbatim codex command with an `@` is typed and read; a pasted delivery is not.
        assert!(Backend::Codex.picker_guard(Verbatim, "/goal see @src/x.ts"));
        assert!(!Backend::Codex.picker_guard(Delivery, "see @src/x.ts"));
    }

    /// Board #422 review P1-C: the strict exact resume is built by each
    /// backend's own construction and fails closed; the manual
    /// `resume_command` keeps every one of its old branches.
    #[test]
    fn resume_exact_carries_the_exact_id_or_refuses() {
        use super::Backend;
        let canonical = [
            (Backend::Claude, "claude --x", "claude --x --resume conv"),
            (Backend::Grok, "grok", "grok --resume conv"),
            (Backend::Omp, "omp", "omp --resume conv"),
            (Backend::Pi, "pi", "pi --session-id conv"),
            (Backend::Kimi, "kimi", "kimi -S conv"),
            (Backend::Dsh, "dsh-headless", "TMM_DSH_SESSION=conv dsh-headless"),
            (Backend::Codex, "command codex --cfg x", "command codex resume conv --cfg x"),
        ];
        for (b, cmd, want) in canonical {
            assert_eq!(b.resume_exact(cmd, "conv", None, "a").as_deref(), Some(want), "{b:?}");
            assert_eq!(b.resume_exact(cmd, "  ", None, "a"), None, "{b:?}: an empty id");
            assert_eq!(b.resume_command(cmd, Some("conv"), None, "a"), want, "{b:?}: the manual form is the same line");
        }
        // Codex: a non-canonical recipe is refused, never returned verbatim
        // (which would start a NEW conversation); the manual form keeps its
        // old verbatim fallback.
        for cmd in ["codex --cfg x", "/opt/wrap-codex.sh", "env A=1 command codex x"] {
            assert_eq!(Backend::Codex.resume_exact(cmd, "conv", None, "a"), None, "{cmd}");
            assert_eq!(Backend::Codex.resume_command(cmd, Some("conv"), None, "a"), cmd);
        }
        assert!(Backend::parse("nope").is_none(), "an unknown backend has no resume at all");
        // Review P1-E: a CLI's recent selector is not an exact id.
        assert_eq!(Backend::Codex.resume_exact("command codex x", "--last", None, "a"), None);
        assert_eq!(Backend::Dsh.resume_exact("dsh-headless", "recent", None, "a"), None);
        assert_eq!(Backend::Claude.resume_exact("claude", "--continue", None, "a"), None);
        assert_eq!(Backend::Claude.resume_exact("claude", "a\nb", None, "a"), None, "a control character");
        // An id with spaces or shell metacharacters is ONE quoted argument.
        assert_eq!(Backend::Claude.resume_exact("claude", "a b;rm x", None, "a").as_deref(), Some("claude --resume 'a b;rm x'"));
        // The manual forms keep their old selectors.
        assert_eq!(Backend::Codex.resume_command("command codex x", None, None, "a"), "command codex resume --last x");
        assert_eq!(Backend::Dsh.resume_command("dsh-headless", None, None, "a"), "TMM_DSH_SESSION=recent dsh-headless");

        // Kiro: only what its OWN store holds for this agent.
        let home = crate::config::test_scratch("tmm-kiro-exact");
        let v2 = home.join("sessions/cli");
        std::fs::create_dir_all(&v2).unwrap();
        let id = "9147464d-a6fc-4391-8597-9263de1ce85f";
        std::fs::write(v2.join(format!("{id}.json")), serde_json::json!({ "session_id": id, "session_state": { "agent_name": "dev" } }).to_string()).unwrap();
        std::fs::write(v2.join("other.json"), serde_json::json!({ "session_id": "mismatch", "session_state": { "agent_name": "dev" } }).to_string()).unwrap();
        let v2cmd = "command kiro-cli chat --agent dev";
        let k = |cmd: &str, id: &str, agent: &str| Backend::Kiro.resume_exact(cmd, id, Some(&home), agent);
        assert_eq!(k(v2cmd, id, "dev").as_deref(), Some(format!("{v2cmd} --resume-id {id}").as_str()));
        assert_eq!(k(v2cmd, id, "ops"), None, "another agent's conversation");
        assert_eq!(k(v2cmd, "missing-id", "dev"), None, "not in the store");
        assert_eq!(k(v2cmd, "other", "dev"), None, "a record naming another id");
        assert_eq!(k(v2cmd, "../x", "dev"), None, "never a path");
        assert_eq!(Backend::Kiro.resume_exact(v2cmd, id, None, "dev"), None, "no home, no proof");
        // The manual v2 form is unchanged: it does not look.
        assert_eq!(Backend::Kiro.resume_command(v2cmd, Some("missing-id"), Some(&home), "dev"), format!("{v2cmd} --resume-id missing-id"));
        // v3: the #379 check, unchanged.
        let v3cmd = "command kiro-cli chat --agent dev --agent-engine v3";
        let sid = "sess_abc";
        let bucket = home.join("sessions").join("bucket1").join(sid);
        std::fs::create_dir_all(&bucket).unwrap();
        std::fs::write(bucket.join("session.json"), serde_json::json!({ "agentMode": "dev" }).to_string()).unwrap();
        assert_eq!(k(v3cmd, sid, "dev").as_deref(), Some(format!("{v3cmd} --resume-id {sid}").as_str()));
        assert_eq!(k(v3cmd, sid, "vibe"), None, "another agentMode");
        assert_eq!(k(v3cmd, "sess_missing", "dev"), None);
        assert_eq!(k(v3cmd, id, "dev"), None, "a v2 id under the v3 engine");
        assert_eq!(k(v2cmd, sid, "dev"), None, "a v3 id under the v2 engine");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Board #362: the `--version` answers as each CLI prints them on this
    /// host (2026-10-15), and the comparison the drift guard makes.
    #[test]
    fn versions_are_read_from_each_clis_own_answer_and_compared_by_number() {
        use super::*;
        assert_eq!(parse_version("kiro-cli 2.31.0\n"), Some(vec![2, 31, 0]));
        assert_eq!(parse_version("kiro-cli-chat 2.28.0"), Some(vec![2, 28, 0]));
        assert_eq!(parse_version("2.1.288 (Claude Code)"), Some(vec![2, 1, 288]));
        assert_eq!(parse_version("codex-cli 0.162.1"), Some(vec![0, 162, 1]));
        assert_eq!(parse_version("v1.2"), Some(vec![1, 2]));
        assert_eq!(parse_version("no version here"), None);
        assert_eq!(parse_version("build 42"), None, "a lone number is not a version");
        let m = |v: &'static str, at_most| Measured { shape: "s", version: v, at_most, screen_grammar: false, words: "s" };
        assert!(newer_than_measured(&[2, 31, 0], &m("2.28.0", false)));
        assert!(newer_than_measured(&[2, 28, 1], &m("2.28.0", false)));
        assert!(newer_than_measured(&[2, 100, 0], &m("2.28.0", false)), "by number, not by text");
        assert!(!newer_than_measured(&[2, 28, 0], &m("2.28.0", false)));
        assert!(!newer_than_measured(&[2, 28], &m("2.28.0", false)), "2.28 is 2.28.0");
        assert!(!newer_than_measured(&[2, 9, 9], &m("2.28.0", false)));
        assert!(newer_than_measured(&[2, 18, 2], &m("2.18.1", true)), "an upper bound counts as its bound");
        assert_eq!(m("2.18.1", true).label(), "≤ 2.18.1");
        assert_eq!(m("2.28.0", false).label(), "2.28.0");
    }

    /// Board #264, measured 2026-09-28: what each CLI's prompt hook reports
    /// after a slash command, one shape per backend file.
    #[test]
    fn each_backend_declares_its_command_echo() {
        assert_eq!(Backend::Kiro.command_echo("/goal", "do x").as_deref(), Some("goal do x"), "kiro strips the slash");
        assert_eq!(Backend::Claude.command_echo("/goal", "do x").as_deref(), Some("/goal do x"), "claude echoes verbatim");
        assert_eq!(Backend::Omp.command_echo("/goal", "do x").as_deref(), Some("do x"), "omp echoes the arguments");
        assert_eq!(Backend::Kimi.command_echo("/goal", "do x").as_deref(), Some("do x"), "kimi echoes the arguments");
        // Per command, only what was measured to fire a prompt hook (validator,
        // #264): every other /name has no receipt row on any backend.
        for b in Backend::ALL {
            for (name, args) in [("/effort", "medium"), ("/model", "k3"), ("/status", ""), ("/usage", ""), ("/goal", "")] {
                assert_eq!(b.command_echo(name, args), None, "{b:?} {name} {args}");
            }
        }
        assert_eq!(Backend::Codex.command_echo("/goal", "do x"), None, "codex fires no prompt hook for a command");
        assert_eq!(Backend::Grok.command_echo("/goal", "do x"), None, "grok submits its own planner text");
    }

    use super::{Backend, FirstPrompt};

    #[test]
    fn parse_and_name_roundtrip_and_names_mirror_all() {
        for (i, b) in Backend::ALL.into_iter().enumerate() {
            assert_eq!(Backend::parse(b.name()), Some(b));
            assert_eq!(Backend::NAMES[i], b.name(), "NAMES stays in ALL's order");
        }
        assert_eq!(Backend::parse(" kiro "), Some(Backend::Kiro), "boundary input is trimmed");
        // kimi is the one CLI without a positional prompt (board #224).
        for b in Backend::ALL {
            let expected = if matches!(b, Backend::Kimi | Backend::Dsh) { FirstPrompt::Typed } else { FirstPrompt::LaunchLine };
            assert_eq!(b.first_prompt(), expected, "{}", b.name());
        }
        assert_eq!(Backend::parse("openclaw"), None, "detection-only, never spawnable");
        assert_eq!(Backend::DEFAULT.name(), "kiro");
    }

    /// Backend names are spelled in `src/backends/` and nowhere else (board
    /// #101/#131; tenet 2: adding a backend touches one file). A quoted
    /// literal outside it is knowledge that has leaked — the class of drift
    /// that let omp miss `registry_save` (2026-09-07). The scan reads every
    /// `src/**/*.rs`, ignores comments, and skips exactly three things:
    /// tests (a file's column-0 `#[cfg(test)]` module and any `*test*` file),
    /// the store.rs seed region fenced by `// backend-seeds:begin/end` (a
    /// seed is registry data), and a statement whose preceding comment block
    /// carries `// backend-quirk(measured): …` — the marker for a measured,
    /// screen-triggered adaptation that generic code has to keep (tmux.rs's
    /// codex beat; the owner accepted it, 2026-09-09. The kiro picker gate
    /// that sat beside it moved to `kiro::picker_open` by board #436: a kiro
    /// delivery never types `@`, and a verbatim `/command` asks it through
    /// `Backend::picker_open`).
    /// Marker comments, never line numbers: the exemption moves with the
    /// code it explains.
    #[test]
    fn backend_literals_live_only_in_backends() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        walk(&root, &mut files);
        files.sort();
        assert!(files.len() > 20, "the walk found only {} files", files.len());

        let literals: Vec<String> = Backend::NAMES.iter().map(|n| format!("\"{n}\"")).collect();
        let mut leaks: Vec<String> = Vec::new();
        let mut scanned = 0usize;
        for path in &files {
            let rel = path.strip_prefix(&root).unwrap().display().to_string();
            if rel.starts_with("backends/") || rel.contains("test") {
                continue;
            }
            scanned += 1;
            let src = std::fs::read_to_string(path).unwrap();
            let lines: Vec<&str> = src.lines().collect();
            let end = lines.iter().position(|l| l.starts_with("#[cfg(test)]")).unwrap_or(lines.len());
            let mut in_seeds = false;
            let mut quirk = false;
            for line in &lines[..end] {
                let t = line.trim_start();
                if t.starts_with("//") {
                    if t.contains("backend-seeds:begin") {
                        in_seeds = true;
                    } else if t.contains("backend-seeds:end") {
                        in_seeds = false;
                    } else if t.contains("backend-quirk(measured):") {
                        quirk = true;
                    }
                    continue;
                }
                // Code line: strip a trailing comment, then look for a literal.
                let code = match t.find("//") {
                    Some(k) if !t[..k].contains('"') => &t[..k],
                    _ => t,
                };
                let hit = literals.iter().any(|l| code.contains(l.as_str()));
                if hit && !in_seeds && !quirk {
                    leaks.push(format!("{rel}: {}", t.trim_end()));
                }
                // A quirk marker covers the statement it introduces; the first
                // code line after the comment block ends its reach.
                if !t.is_empty() {
                    quirk = false;
                }
            }
        }
        assert!(scanned >= 20, "scanned only {scanned} files");
        assert!(
            leaks.is_empty(),
            "backend names spelled outside src/backends/ (move the knowledge, or fence a seed / mark a measured quirk): {leaks:#?}"
        );
        // The fences must still be there for the exemption to mean anything —
        // in whichever store file holds the seeds (store/ split, board #147).
        let fenced = files.iter().any(|p| {
            let s = std::fs::read_to_string(p).unwrap();
            s.contains("backend-seeds:begin") && s.contains("backend-seeds:end")
        });
        assert!(fenced, "no file carries the backend-seeds fence");
        // The measured quirk of the tmux layer, the beat before a line's Enter (codex 0.148.0, kiro's picker guard): in
        // the write of a line, which board #261 moved from tmux.rs into tmux/write.rs.
        let marked: usize = ["tmux.rs", "tmux/write.rs"]
            .iter()
            .map(|f| std::fs::read_to_string(root.join(f)).unwrap().matches("backend-quirk(measured):").count())
            .sum();
        assert!(marked >= 1, "the tmux layer (tmux.rs, tmux/write.rs) lost its quirk marker");
    }

    /// `describe` derives resource names by convention; this is where the
    /// convention is enforced (board #130): every spawnable backend ships
    /// its avatar under public/assets and its colour token in app.css, and
    /// the list's first entry is the documented default.
    #[test]
    fn every_backend_has_its_avatar_and_colour_token() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let css = std::fs::read_to_string(root.join("src/app.css")).unwrap();
        for b in Backend::ALL {
            let icon = root.join("public/assets").join(format!("{}.svg", b.name()));
            assert!(icon.is_file(), "{} avatar missing: {}", b.name(), icon.display());
            assert!(css.contains(&format!("--backend-{}:", b.name())), "{} colour token missing from app.css", b.name());
        }
        let list = Backend::list_json();
        assert_eq!(list[0]["name"], Backend::DEFAULT.name());
        assert_eq!(list.as_array().unwrap().len(), Backend::ALL.len());
        assert_eq!(list[4]["efforts"].as_array().unwrap().len(), Backend::Omp.effort_values().len());
        assert_eq!(list[5]["efforts"].as_array().unwrap().len(), Backend::Kimi.effort_values().len());
    }
}
