//! What an agent's name is, and how a chat body addresses one (board #248).
//! A LEAF module, no gated dependency, so the phone's server and the `tmm`
//! binary read addresses by the same rule as the desktop.
//!
//! `name_char` is the ONE definition of a name character: `projects::agents::
//! valid_name` builds names from it and `mention_names` reads addresses with
//! it, so a name can never hold a character the parser would cut, and the
//! parser can never read past a name (orchestrator, #248).

/// A character an agent name may contain: a letter or digit of any script
/// (a Chinese agent name is an ordinary name), `-` or `_`. No `.`: a name is
/// also a tmux target and an `@address`, where a dot is a separator/host.
pub fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_')
}

/// The `@` addresses in a chat body — the ONE server reading of who a message
/// names (board #248). `deliver_mentions`, the room's stored `to`, and the
/// `tmm send` "has a recipient" check all use it; the client's
/// `mentionTokens` (hub.ts) mirrors it case for case.
///
/// Two edges, both from `name_char` — the same set `valid_name` admits:
///
/// * The `@` must START a word: at the start of the body, or after anything
///   that is not an email/host character (ASCII letter or digit, `_`, `.`,
///   `-`). So `me@bob.dev`, `a@bob` and `pkg@2.4.0` name nobody, while
///   `(@bob)`, `"@bob"`, `/@bob` and a CJK character right before it
///   (`请@bob`, which the owner writes) still address bob.
/// * The address is the run of name characters after it, so trailing
///   punctuation of any kind ends it: `(@bob)`, `@bob，`, `@bob。` and
///   `**@bob**` name bob. A run followed by `.` plus a name character, or by
///   another `@`, is a host or an address, not a name (`@bob.dev`, `@a@b`).
///
/// Before #248 every `@` split and the address ran to the next whitespace, so
/// `mail a@bob` typed into bob's pane while `(@bob)` and `@bob，` reached
/// nobody.
pub fn mention_names(body: &str) -> Vec<String> {
    mention_spans(body).into_iter().map(|(a, b)| body[a..b].to_string()).collect()
}

/// Where `mention_names` reads each address: the byte range of the NAME
/// (after its `@`). The one parser; `Names::show_body` maps through it.
fn mention_spans(body: &str) -> Vec<(usize, usize)> {
    let in_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    let mut out = Vec::new();
    for (i, _) in body.match_indices('@') {
        if body[..i].chars().next_back().is_some_and(in_word) {
            continue;
        }
        let rest = &body[i + 1..];
        let end = rest.find(|c: char| !name_char(c)).unwrap_or(rest.len());
        let mut after = rest[end..].chars();
        let host = match after.next() {
            Some('@') => true,
            Some('.') => after.next().is_some_and(name_char),
            _ => false,
        };
        if end > 0 && !host {
            out.push((i + 1, i + 1 + end));
        }
    }
    out
}

/// `body` with each address `mention_names` reads mapped through `to`
/// (board #80): a team text that names its own members, given to a copy of
/// the team whose members were started under other names. Only whole
/// addresses change, by the one parser; one inside a backtick code span is
/// code, not an address, and is kept. `to` answers `None` to keep a name.
pub fn readdress(body: &str, to: &dyn Fn(&str) -> Option<String>) -> String {
    let ticks: Vec<usize> = body.match_indices('`').map(|(i, _)| i).collect();
    let in_code = |at: usize| ticks.chunks(2).any(|p| p.len() == 2 && p[0] < at && at < p[1]);
    let mut out = String::with_capacity(body.len());
    let mut at = 0;
    for (a, b) in mention_spans(body) {
        if in_code(a) {
            continue;
        }
        if let Some(name) = to(&body[a..b]) {
            out.push_str(&body[at..a]);
            out.push_str(&name);
            at = b;
        }
    }
    out.push_str(&body[at..]);
    out
}

/// A body that is a SLASH COMMAND for an agent's CLI (board #274): optionally
/// one leading `@name` (ASCII word characters, `.`, `-`) or `@all`, then a
/// first token `/word` — a letter, then letters, digits, `_` or `-` — ending
/// at whitespace or the end. `(to, command)`; `to` is empty when there is no
/// address. `None` for prose, a path (`/usr/bin`) or two addresses.
///
/// This is the composer's `slashCommand` (hub.ts), mirrored case for case:
/// `hub.test.ts` reads `a_slash_command_is_read_like_the_composer` out of
/// this file and runs the client over the same rows, so `tmm send` and the
/// composer cannot disagree about what `@bob /compact` is.
pub fn slash_command(text: &str) -> Option<(String, String)> {
    let body = text.trim();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (to, rest) = match body.strip_prefix('@') {
        Some(after) if after.starts_with(word) => {
            let end = after.find(|c: char| !(word(c) || c == '.' || c == '-')).unwrap_or(after.len());
            let tail = &after[end..];
            if !tail.starts_with(char::is_whitespace) {
                return None;
            }
            (&after[..end], tail.trim())
        }
        _ => ("", body),
    };
    let cmd = rest.strip_prefix('/')?;
    if !cmd.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let end = cmd.find(|c: char| !(word(c) || c == '-')).unwrap_or(cmd.len());
    if !cmd[end..].is_empty() && !cmd[end..].starts_with(char::is_whitespace) {
        return None;
    }
    Some((to.to_string(), rest.to_string()))
}

/// A line as its producer typed it (board #279): `text` is what goes into
/// the pane, the one text its echo is matched against; `ask_at` is the byte
/// where the stamped line starts inside it — 0 when nothing leads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub text: String,
    pub ask_at: usize,
}

/// Between a Team context block and the line it accompanies.
const CONTEXT_GAP: &str = "\n\n";

/// What a Team agent is TYPED (board #279, owner 2026-09-29 10:49: "把这个放在
/// 前面，然后把真正给 Agent 发送的最后的消息放到它的后面"): the room context
/// first, the stamped line it accompanies LAST, so the last thing the model
/// reads is what it must answer. The producer knows where the line starts,
/// so it says so (`ask_at`) — nothing later finds it by reading the text.
pub fn context_first(line: &str, context: Option<&str>) -> Typed {
    match context {
        Some(context) => Typed { text: format!("{context}{CONTEXT_GAP}{line}"), ask_at: context.len() + CONTEXT_GAP.len() },
        None => Typed { text: line.to_string(), ask_at: 0 },
    }
}

/// How a typed line is SHOWN (board #279): the ask first, then the context
/// that led it — the two parts `context_first` recorded, split at its own
/// `ask_at`, never parsed back out of the text (orchestrator 13:24). A stored
/// prompt is cut at 1024 chars while a context block runs to 12 KiB, so the
/// typed order would show only the context. An offset that does not split
/// `text` into those two parts (a stale row, a char boundary it misses) shows
/// the text as typed. Pure; the same bytes, reordered.
pub fn shown(text: &str, ask_at: usize) -> String {
    if ask_at == 0 {
        return text.to_string();
    }
    match (text.get(..ask_at).and_then(|c| c.strip_suffix(CONTEXT_GAP)), text.get(ask_at..)) {
        (Some(context), Some(ask)) if !context.is_empty() && !ask.is_empty() => format!("{ask}{CONTEXT_GAP}{context}"),
        _ => text.to_string(),
    }
}

/// Senders of the REQUESTS in a submitted prompt — the ONE reading of whom a
/// turn's final reply is addressed to (#256, #257). Every stamped line
/// `[tmm chat …] sender: body` counts once, in order; automatic `[reply]`
/// and legacy `[done]` deliveries are results, not requests. The reply edge
/// parses a live prompt with it, and the activity log stores its answer
/// beside the (display-truncated) prompt text, so recovery after a restart
/// reads the same senders even when a combined prompt of held lines runs
/// past the log's text limit.
///
/// The human is a requester too (board #289, owner 2026-09-30: filter the
/// room to what is addressed to me): a stamped `human:` line (the composer,
/// a human `tmm send`), and a prompt with no stamp at all, which only a
/// person typing into the pane produces — except a `/command` (the app types
/// those for any sender, #274) and the legacy spawn kick. The reply is
/// RECORDED to the human (`to`); it is never typed anywhere (`RoomPoster`).
pub fn requesters(prompt: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut stamped = false;
    for line in prompt.lines() {
        let Some(after_stamp) = line
            .strip_prefix("[tmm chat] ")
            .or_else(|| line.strip_prefix("[tmm chat ").and_then(|s| s.split_once("] ").map(|(_, rest)| rest)))
        else {
            continue;
        };
        stamped = true;
        let Some((sender, body)) = after_stamp.split_once(": ") else { continue };
        let sender = sender.trim();
        let body = body.trim_start();
        if sender.is_empty()
            || body.starts_with("[reply]")
            || body.starts_with("[done]")
            || targets.iter().any(|s| s == sender)
        {
            continue;
        }
        targets.push(sender.to_string());
    }
    if !stamped && typed_in_the_pane(prompt) {
        targets.push(HUMAN.to_string());
    }
    targets
}

/// A reply's quote token (board #290, owner 2026-09-30: 引用一条消息去回复，
/// 发给 Agent 时带上引用的内容). The quote rides IN the delivered line, so the
/// agent needs no lookup and the record is self-contained (reference by
/// content, not by index): `[re <sender> <HH:MM>: 「<excerpt>」] `. The
/// excerpt is the quoted body's first non-empty line, whitespace squashed,
/// cut to `QUOTE_CHARS` characters with `…`. Two characters are replaced
/// inside it, and only there: `@` → `＠`, because every mention parser (this
/// file's `mention_names`, the client's `mentionTokens`) reads ASCII `@`
/// only, so quoting "@lead please" never delivers to lead; `」` → `”`, so
/// the first `」]` always ends the token (`parseQuote`, hub.ts). The ONE
/// formatter: `hub_post`'s `re` builds it from the server's own row for the
/// composer and `tmm send --re` alike.
pub fn quote_token(sender: &str, hhmm: &str, body: &str) -> String {
    let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let squashed: String = first.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut excerpt: String = squashed.chars().take(QUOTE_CHARS).collect();
    if squashed.chars().count() > QUOTE_CHARS {
        excerpt = format!("{}…", excerpt.trim_end());
    }
    let excerpt = unaddressed(&excerpt).replace('」', "”");
    format!("[re {sender} {hhmm}: 「{excerpt}」] ")
}

/// A word the room reads as a ROUTE rather than an agent (board #507 review
/// P1-B): `@all` broadcasts and `@human` is the person. Nothing that EXPANDS
/// to agent names may ever produce one, or the expansion would be read as a
/// second, wider address. Case-insensitive, like `board_assignee`'s refusal
/// of `all`: a narrower rule here only ever drops a name.
pub fn is_routing_word(name: &str) -> bool {
    name.eq_ignore_ascii_case("all") || name.eq_ignore_ascii_case("human")
}

/// Text we QUOTE inside a line we are about to post carries no routing:
/// `@` → `＠`. Every mention parser reads ASCII `@` only (`mention_names`
/// here, `mentionTokens` on the client), so a quoted "@lead please" is read
/// by a human and delivered to nobody.
///
/// The ONE rule, in one place (board #290 for a reply's quote; board #367
/// review P1-A for a board hand-off, where an issue TITLE rides in the
/// delivered line: "修复 @all 的投递" would otherwise have typed a hand-off
/// meant for one agent into every pane in the project — quoted words must
/// never be an address).
pub fn unaddressed(text: &str) -> String {
    text.replace('@', "＠")
}

/// How much of the quoted line a reply carries.
pub const QUOTE_CHARS: usize = 120;

/// The human's identity in a room: no pane, never typed into.
pub const HUMAN: &str = "human";

/// An unstamped prompt a person typed into the pane: not empty, not a
/// `/command`, not a legacy spawn kick (`[YYYY-MM-DD HH:MM] (session start)`
/// or `[…] Start now: …`, the client's `isSessionStart`).
fn typed_in_the_pane(prompt: &str) -> bool {
    let t = prompt.trim();
    let kick = t.starts_with('[') && (t.ends_with("(session start)") || t.split_once("] ").is_some_and(|(_, r)| r.starts_with("Start now:")));
    !t.is_empty() && !t.starts_with('/') && !kick
}

/// The reply edge's targets that have a pane to type into (board #289): the
/// human is recorded as a recipient, never typed to.
pub fn pane_targets(reply_to: &[String]) -> impl Iterator<Item = &String> {
    reply_to.iter().filter(|t| *t != HUMAN)
}


/// One agent's names in a project (board #20, owner 2026-11-05 13:25: "文件
/// 存储的是实际的路径，在前端页面展示以及聊天会话里的是逻辑上的名字"): its
/// PHYSICAL name (`agent`: the window, home, `TMM_AGENT`, every store key,
/// never changed), its current `label` (what people read and type) and its
/// previous labels (`aliases`), which stay reserved and keep resolving.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Label {
    pub agent: String,
    pub label: String,
    pub aliases: Vec<String>,
}

/// A project's agent names: the ONE resolution (`resolve`, any name an agent
/// has or had to its physical name, at every addressing door) and the ONE
/// display (`shown`/`show_body`, any of those names to the current label,
/// when a stored row is READ; stored rows are never rewritten). A LEAF type,
/// so the server and `tmm` map names by the same rule. An agent with no row
/// is its own name.
#[derive(Debug, Clone, Default)]
pub struct Names(Vec<Label>);

impl Names {
    pub fn new(labels: Vec<Label>) -> Names {
        Names(labels)
    }

    /// The wire shape `[{agent, label, aliases}]`; a malformed row is skipped.
    pub fn from_json(v: &serde_json::Value) -> Names {
        Names(v.as_array().map(|rows| rows.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect()).unwrap_or_default())
    }

    pub fn labels(&self) -> &[Label] {
        &self.0
    }

    fn of(&self, name: &str) -> Option<&Label> {
        self.0.iter().find(|l| l.agent == name || l.label == name || l.aliases.iter().any(|a| a == name))
    }

    /// The physical name `name` addresses: itself unless it is an agent's
    /// label or previous label.
    pub fn resolve<'a>(&'a self, name: &'a str) -> &'a str {
        self.of(name).map_or(name, |l| l.agent.as_str())
    }

    /// The agents `body` addresses (board #31): each `mention_names` address
    /// through `resolve`, ONCE, in the order first named, so an old label,
    /// the current label and the physical name of one agent are one
    /// recipient. What is stored as `to` and what delivery types into.
    pub fn addressed(&self, body: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in mention_names(body) {
            let agent = self.resolve(&m);
            if !out.iter().any(|a| a == agent) {
                out.push(agent.to_string());
            }
        }
        out
    }

    /// What is shown for `name`: its agent's current label, else itself.
    pub fn shown<'a>(&'a self, name: &'a str) -> &'a str {
        self.of(name).map_or(name, |l| l.label.as_str())
    }

    /// A stored body as it is shown now: every address `mention_names` reads,
    /// and the subject of a `[tmm] <verb> <subject>` lifecycle line, mapped to
    /// the current label. Nothing else changes.
    pub fn show_body(&self, body: &str) -> String {
        if self.0.is_empty() {
            return body.to_string();
        }
        let mut spans = mention_spans(body);
        if let Some(rest) = body.strip_prefix("[tmm] ") {
            // The words of a lifecycle line that name agents: its subject
            // (`[tmm] spawned <name> …`) and a command line's targets after
            // its arrow (`[tmm] /compact → a, b (…)`).
            let word = |start: usize| {
                let end = body[start..].find(|c: char| c.is_whitespace() || c == ',').map_or(body.len(), |e| start + e);
                (end > start && body[start..end].chars().all(name_char)).then_some((start, end))
            };
            if let Some(sp) = rest.find(' ') {
                spans.extend(word("[tmm] ".len() + sp + 1));
            }
            if let Some(arrow) = body.find(" → ") {
                let mut at = arrow + " → ".len();
                while let Some((a, b)) = word(at) {
                    spans.push((a, b));
                    match body[b..].strip_prefix(", ") {
                        Some(_) => at = b + 2,
                        None => break,
                    }
                }
            }
            spans.sort();
            spans.dedup();
        }
        let mut out = String::with_capacity(body.len());
        let mut at = 0;
        for (a, b) in spans {
            out.push_str(&body[at..a]);
            out.push_str(self.shown(&body[a..b]));
            at = b;
        }
        out.push_str(&body[at..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn squad() -> Names {
        Names::new(vec![
            Label { agent: "builder".into(), label: "bob".into(), aliases: vec!["bobby".into(), "bo".into()] },
            Label { agent: "validator".into(), label: "validator".into(), aliases: vec!["val".into()] },
        ])
    }

    /// Board #20: an agent's physical name, its current label and every
    /// previous label resolve to the PHYSICAL name; anything else is itself.
    #[test]
    fn names_resolve_physical_current_and_previous_labels_to_the_physical_name() {
        let n = squad();
        for name in ["builder", "bob", "bobby", "bo"] {
            assert_eq!(n.resolve(name), "builder", "{name}");
        }
        assert_eq!(n.resolve("val"), "validator", "a reset agent's previous label still resolves");
        assert_eq!(n.resolve("validator"), "validator");
        assert_eq!(n.resolve("reviewer"), "reviewer", "an agent with no label is its own name");
        assert_eq!(n.resolve("all"), "all");
        assert_eq!(n.resolve("Bob"), "Bob", "names are exact, like window names");
    }

    /// Board #20: what is SHOWN for an agent is its current label, whichever
    /// of its names a stored row used.
    #[test]
    fn names_show_the_current_label_for_any_name() {
        let n = squad();
        for name in ["builder", "bob", "bobby"] {
            assert_eq!(n.shown(name), "bob", "{name}");
        }
        assert_eq!(n.shown("val"), "validator");
        assert_eq!(n.shown("reviewer"), "reviewer");
        assert_eq!(n.shown("human"), "human");
    }

    /// Board #20: a stored body is mapped when READ, never rewritten: every
    /// @address the parser reads, and a `[tmm]` lifecycle line's subject.
    /// What the parser does not read as an address is left alone.
    #[test]
    fn a_stored_body_shows_current_labels_for_its_addresses_and_lifecycle_subject() {
        let n = squad();
        assert_eq!(n.show_body("@builder please hand @bobby's patch to @val, cc @reviewer @all"),
            "@bob please hand @bob's patch to @validator, cc @reviewer @all");
        assert_eq!(n.show_body("(@builder) 请@bo，看一下"), "(@bob) 请@bob，看一下");
        assert_eq!(n.show_body("mail me@builder.dev or builder"), "mail me@builder.dev or builder", "not an address, not a lifecycle line");
        assert_eq!(n.show_body("[tmm] spawned builder — team dev-squad"), "[tmm] spawned bob — team dev-squad");
        assert_eq!(n.show_body("[tmm] restarted bobby"), "[tmm] restarted bob");
        assert_eq!(n.show_body("[tmm] spawned reviewer"), "[tmm] spawned reviewer");
        assert_eq!(n.show_body("[tmm] /compact → builder, val (not run for x)"), "[tmm] /compact → bob, validator (not run for x)", "a command line's targets after the arrow");
        assert_eq!(n.show_body("[tmm] /model x → →"), "[tmm] /model x → →", "nothing that is not a name");
        assert_eq!(n.show_body("@builder → builder"), "@bob → builder", "only a [tmm] line's arrow names targets");
        assert_eq!(Names::default().show_body("@builder hi"), "@builder hi");
    }

    /// Board #31: the agents a body addresses, each ONCE by its physical name,
    /// in the order first named: an old label, the current label and the
    /// physical name of one agent are one recipient.
    #[test]
    fn a_body_addresses_each_agent_once() {
        let n = Names::from_json(&serde_json::json!([{ "agent": "builder", "label": "bob", "aliases": ["bobby"] }]));
        assert_eq!(n.addressed("@bobby @builder @bob and @builder"), vec!["builder".to_string()]);
        assert_eq!(n.addressed("@reviewer @all @bob @reviewer"), vec!["reviewer".to_string(), "all".to_string(), "builder".to_string()]);
        assert_eq!(n.addressed("no address"), Vec::<String>::new());
    }

    /// Board #20: the wire shape `[{agent, label, aliases}]` (hub_log, board,
    /// hub_agents) reads back into the same Names; a malformed row is skipped.
    #[test]
    fn names_read_from_the_wire_shape() {
        let v = serde_json::json!([
            { "agent": "builder", "label": "bob", "aliases": ["bobby"] },
            { "agent": "x" },
            "junk",
        ]);
        let n = Names::from_json(&v);
        assert_eq!((n.resolve("bobby"), n.shown("builder")), ("builder", "bob"));
        assert_eq!(n.shown("x"), "x");
        assert_eq!(serde_json::to_value(squad().labels()).unwrap()[0], serde_json::json!({ "agent": "builder", "label": "bob", "aliases": ["bobby", "bo"] }));
    }

    /// Board #248: the ONE case table for both sides — `hub.test.ts` reads
    /// these rows out of this file and runs the client's `mentionTokens` over
    /// them, so keep each row on one line, `("<body>", vec![…]),`.
    #[test]
    fn an_address_must_start_a_word() {
        for (body, tokens) in [
            ("@bob look", vec!["bob"]),
            ("look @bob", vec!["bob"]),
            ("@bob: now, @alice.", vec!["bob", "alice"]),
            ("(@bob) and \"@alice\" and **@carol**", vec!["bob", "alice", "carol"]),
            ("mail me at a@bob.dev", vec![]),
            ("a@bob", vec![]),
            ("x.y@bob and first-last@bob", vec![]),
            ("npm i pkg@2.4.0", vec![]),
            ("see @bob.dev", vec![]),
            ("请@bob 看看，@alice，不急。@builder-2。", vec!["bob", "alice", "builder-2"]),
            ("@kiro/@claude", vec!["kiro", "claude"]),
            ("@a@b", vec![]),
            ("@ alone, @, @!", vec![]),
            ("line one\n@bob line two", vec!["bob"]),
            ("@all standup", vec!["all"]),
            // Unicode parity with the client (validator, #248): a non-BMP
            // letter after `.` is a host; a combining vowel sign is Alphabetic.
            ("@bob.𐐀", vec![]),
            ("see @bob.𐐀 and @राम, ok", vec!["राम"]),
            ("@𐐀𐐁 hi", vec!["𐐀𐐁"]),
            // U+0345 (combining ypogegrammeni) is Alphabetic but neither a
            // Letter nor a Number: a name character here and on the client.
            ("@bob.ͅ x", vec![]),
            ("@bobͅ hi", vec!["bobͅ"]),
        ] {
            assert_eq!(mention_names(body), tokens, "{body:?}");
        }
    }

    /// Board #290: the ONE quote case table. `hub.test.ts` reads these rows
    /// out of this file and runs `parseQuote` and `mentionTokens` over them,
    /// so both sides agree: keep each row on one line,
    /// `("<sender>", "<body>", "<token>"),`.
    #[test]
    fn a_quote_token_carries_the_first_line_and_addresses_nobody() {
        let cases: &[(&str, &str, &str)] = &[
            ("lead", "@lead please review #289\nsecond line", "[re lead 10:41: 「＠lead please review #289」] "),
            ("human", "\n\n  spaced   out  \n", "[re human 10:41: 「spaced out」] "),
            ("dev", "a 」] trick @all", "[re dev 10:41: 「a ”] trick ＠all」] "),
            ("dev", "", "[re dev 10:41: 「」] "),
            ("dev", "@builder-2 see mail a@b.dev", "[re dev 10:41: 「＠builder-2 see mail a＠b.dev」] "),
        ];
        let long = "字".repeat(130);
        assert_eq!(quote_token("dev", "10:41", &long), format!("[re dev 10:41: 「{}…」] ", "字".repeat(120)), "cut at QUOTE_CHARS with …");
        for (sender, body, want) in cases {
            let got = quote_token(sender, "10:41", body);
            assert_eq!(&got, want, "{body:?}");
            assert!(mention_names(&got).is_empty(), "a quote addresses nobody: {got}");
            assert_eq!(got.matches("」]").count(), 1, "one end: {got}");
        }
        // A reply's own addresses still work around the quote.
        let reply = format!("@builder {}which P1?", quote_token("lead", "10:41", "@lead ok"));
        assert_eq!(mention_names(&reply), vec!["builder".to_string()]);
    }

    /// Board #274: the ONE case table for `slash_command` and the composer's
    /// `slashCommand` — `hub.test.ts` reads these rows out of this file, so
    /// keep each on one line, `("<body>", "<to>", "<command>"),`; an empty
    /// command means "not a command".
    #[test]
    fn a_slash_command_is_read_like_the_composer() {
        for (body, to, command) in [
            ("@kiro /compact", "kiro", "/compact"),
            ("/compact", "", "/compact"),
            ("  @kiro   /compact  ", "kiro", "/compact"),
            ("@kiro /model claude-opus-5.5", "kiro", "/model claude-opus-5.5"),
            ("@all /compact", "all", "/compact"),
            ("@kiro-2 /clear", "kiro-2", "/clear"),
            ("@kiro /goal ship it\nthen stop", "kiro", "/goal ship it\nthen stop"),
            ("@kiro hi /compact", "", ""),
            ("@a @b /compact", "", ""),
            ("@kiro", "", ""),
            ("@kiro/compact", "", ""),
            ("/usr/bin/ls", "", ""),
            ("@kiro /usr/bin", "", ""),
            ("/7up", "", ""),
            ("/", "", ""),
            ("hello /compact", "", ""),
            ("@请 /compact", "", ""),
        ] {
            let want = (!command.is_empty()).then(|| (to.to_string(), command.to_string()));
            assert_eq!(slash_command(body), want, "{body:?}");
        }
    }

    /// Board #289: the human is a requester — a stamped `human:` line or an
    /// unstamped prompt (a person typing in the pane) — but never a pane
    /// target. A `/command`, a spawn kick, `[reply]` and `[done]` ask nothing.
    #[test]
    fn the_human_is_a_requester_but_never_a_pane_target() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(requesters("[tmm chat 2026-09-30 10:53] human: @dev ship it"), v(&["human"]));
        assert_eq!(requesters("fix the flaky test please"), v(&["human"]), "typed straight into the pane");
        assert_eq!(requesters("[tmm chat 2026-09-30 10:53] human: @dev a\n\n[tmm chat 2026-09-30 10:54] lead: @dev b"), v(&["human", "lead"]));
        assert_eq!(requesters("[tmm chat 2026-09-30 10:54] lead: @dev b"), v(&["lead"]));
        for none in ["/compact", "  ", "[2026-08-17 16:31] (session start)", "[2026-08-17 16:31] Start now: read the brief", "[tmm chat 2026-09-30 10:55] lead: [reply] done", "[tmm chat 2026-09-30 10:55] w: [done] old"] {
            assert!(requesters(none).is_empty(), "{none:?}");
        }
        let edge = v(&["human", "lead"]);
        assert_eq!(pane_targets(&edge).collect::<Vec<_>>(), vec!["lead"], "recorded to the human, typed only to lead");
    }

    /// Board #258 (R1): a line carrying the context field after its stamp reads the same requesters as without it,
    /// on the first line and on a later line of a combined prompt; a `[reply]` with the field is still a result.
    #[test]
    fn the_context_field_after_a_stamp_changes_no_requester() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(requesters("[tmm chat 2026-12-11 21:12 ctx 47%] lead: @dev go"), v(&["lead"]));
        assert_eq!(requesters("[tmm chat 12:00 ctx 9%] human: @dev a\n\n[tmm chat 12:01] lead: @dev b"), v(&["human", "lead"]));
        assert!(requesters("[tmm chat 2026-12-11 21:12 ctx 47%] lead: [reply] done").is_empty());
    }

    /// Board #279 (orchestrator 13:24): the producer's parts in, the typed
    /// text and its display out. Typed: context first, the line last; shown:
    /// the line first, then its context — the same bytes, split where the
    /// producer said, whatever either part contains.
    #[test]
    fn a_team_line_is_typed_context_first_and_shown_ask_first() {
        let context = "[tmm team context — x]\n[09-29 10:41] lead -> writer: row\n[/tmm team context]";
        // An ask that quotes a whole block, blank lines, multibyte text.
        let line = format!("[tmm chat 2026-09-29 10:42] lead: @writer ask 中文\n\n{context}\n\nthird");
        let typed = context_first(&line, Some(context));
        assert_eq!(typed.text, format!("{context}\n\n{line}"));
        assert_eq!(&typed.text[typed.ask_at..], line, "ask_at is where the line starts");
        assert_eq!(shown(&typed.text, typed.ask_at), format!("{line}\n\n{context}"));
        assert_eq!(requesters(&typed.text), vec!["lead".to_string()]);
        // No context: typed and shown as is.
        let solo = context_first(&line, None);
        assert_eq!((solo.text.as_str(), solo.ask_at), (line.as_str(), 0));
        assert_eq!(shown(&solo.text, 0), line);
        // An offset that does not split the text into those two parts shows
        // the text as typed: past the end, inside a char, no gap before it.
        let at_han = line.find('中').unwrap() + 1;
        for bad in [typed.text.len() + 5, at_han, typed.ask_at - 1, typed.text.len()] {
            assert_eq!(shown(&typed.text, bad), typed.text, "ask_at {bad}");
        }
        assert_eq!(shown(&line, at_han), line, "inside a multibyte char: no panic, as typed");
    }

    /// Board #80: only whole addresses, by the one parser, and none inside a
    /// code span.
    #[test]
    fn readdress_maps_whole_addresses_and_leaves_code_and_words() {
        let to = |n: &str| match n { "validator" => Some("validator-2".to_string()), "rev" => Some("rev-2".to_string()), _ => None };
        assert_eq!(
            readdress("hands it to @validator; (@rev), me@validator.dev, @validators, `tmm send \"@validator\"`, @human.", &to),
            "hands it to @validator-2; (@rev-2), me@validator.dev, @validators, `tmm send \"@validator\"`, @human."
        );
        assert_eq!(readdress("no addresses", &to), "no addresses");
    }

}
