# Installing TeamMux

This is the one install guide. A person can follow it, and it is written so that a coding agent can follow it
alone: point your agent at the published guide,
`https://github.com/maxlumo/teammux/releases/latest/download/INSTALL.md`, and say "install TeamMux here and set up
the recommended team". That copy belongs to the latest release: it downloads that release's `tmm` where one is
published for the machine, and builds from source otherwise. This file in the repository
(`https://raw.githubusercontent.com/maxlumo/teammux/main/INSTALL.md`) belongs to no release and always builds from
source.

TeamMux runs on the machine whose tmux you want to reach. Two pieces run there:

- **the gateway** (`tmm gateway`): the server, as a per-user background service. Phones, browsers and the desktop
  app connect to it.
- **`tmm`**: the command line that agents and people use to talk to it.

## For the agent doing the install

You are installing TeamMux for the person at this computer and setting up a team of four agents for them. Follow the
steps in order. After each step check the result it names; on a failure, do what the step says, and if it says
nothing, stop and tell the person what you ran and what it printed.

Steps marked **PERSON** need something only the person holds: a password for `sudo`, a sign-in, an API key, or a
decision. Ask them, and let them type secrets themselves. Never put a secret into your chat, a file you write, or a
command line, and never read one back: what you print goes to your own model provider.

### 1. Check what is here

```bash
rm -f ~/.teammux-tools/run; if [ -e ~/.teammux-tools/run ]; then echo "NOT CLEARED: ~/.teammux-tools/run is still there: the tools directory cannot be written"; false
else uname -sm; command -v git curl tmux cc make pkg-config cargo node pnpm; fi
```

Linux and macOS are supported (`uname -s` is `Linux` or `Darwin`). Anything missing is added in step 2. The first
line clears THIS run's decision (`~/.teammux-tools/run`, written in step 4): what an earlier run of this guide was
allowed to touch grants nothing to this one. On `NOT CLEARED` (the file could not be removed, for example a
directory that is not writable): stop and tell the person; go no further.

Then the variables by which `tmm` and the gateway would take a server, a login token, an address or an identity from
your environment instead of this install's own (names only, presence only, even when empty; never print a value: a
token is a secret):

```bash
for n in HOST PORT TOKEN TMUX_SOCKET TLS_CERT TLS_KEY SCROLLBACK DISCONNECT_GRACE_SECS KIRO_ENGINE AGENT_CAP; do printenv "$n" >/dev/null && echo "$n is set"; done
env | sed -n 's/^\(TMM_[A-Za-z0-9_]*\)=.*/\1 is set/p'
```

If a `TMM_…` name is set, you are yourself running inside another TeamMux: its server and token would receive this
install's commands. **PERSON (decision):** tell them the names, and that the install runs in a shell where all of
them are unset (step 2 writes that shell's setup; no profile of theirs is changed). Go on only once they say.

And the one that decides WHERE TeamMux keeps its configuration (its config root), so which TeamMux `tmm` works on:

```bash
printenv XDG_CONFIG_HOME >/dev/null && echo "XDG_CONFIG_HOME is set: it decides where TeamMux keeps its configuration"
```

It is not unset (it may be the person's own setting, and every program of theirs reads it). Step 4, item 2 finds
out whether a TeamMux already lives in the root it names, before anything is written.

Then the road: a downloaded release, or a build from source. The first line is this guide's RELEASE LINE: empty in
the repository; in a published guide it names that release's own download address, written there when the release
was made (never `latest`, and never taken from your environment). Copy the block as it stands:

```bash
release_base=''   # THE RELEASE LINE: the download address of the release this guide belongs to; empty: none
T=~/.teammux-tools; command -v curl >/dev/null || { echo "NO CURL: the road cannot be decided without curl"; false; } &&
{ mkdir -p "$T/release" || { echo "NO TOOLS DIRECTORY: ~/.teammux-tools cannot be made"; false; }; } && sums=$(mktemp "$T/release/SHA256SUMS.XXXXXX") &&
case $(uname -sm) in "Linux x86_64") asset=tmm-linux-x86_64.tar.gz;; "Linux aarch64") asset=tmm-linux-aarch64.tar.gz;; "Darwin arm64") asset=tmm-macos-arm64.tar.gz;; *) asset=;; esac &&
if [ -z "$release_base" ]; then road="source main"; why="this guide belongs to no release"
elif [ -z "$asset" ]; then road="source ${release_base##*/}"; why="the release has no tmm for $(uname -sm)"
elif ! curl -fsSL "$release_base/SHA256SUMS" -o "$sums"; then road="source ${release_base##*/}"; why="the release could not be downloaded"
elif ! grep -q " $asset\$" "$sums"; then road="source ${release_base##*/}"; why="the release lists no $asset"
else road="release $release_base $asset $sums"; why="its $asset"; fi &&
{ { rm -f "$T/road" && echo "$road" > "$T/road"; } 2>/dev/null || { echo "NOT RECORDED: the tools directory cannot be written: stop"; false; }; } && echo "road: ${road%% *} (${why})"
```

`road: release (…)`: steps 2 and 3 take the release road: no compiler, no Rust, no Node. `road: source (…)`: they
build from source, as the reason says (on a published guide, from that release's own tag). Say which in step 8.
`NO CURL`: curl is needed on both roads, and the road cannot be decided without it. **PERSON (sudo / admin):** show
them the line for their system (Debian, Ubuntu: `sudo apt-get install -y curl ca-certificates`; Fedora: `sudo dnf
install -y curl`; macOS has curl), then run this block again. `NO TOOLS DIRECTORY` or `NOT RECORDED`: stop and tell
the person.

### 2. Add the prerequisites

**PERSON (sudo / admin):** the system packages. Show the person the line for their system and road and let them run it.

- Release road: tmux, curl and git (step 5 makes the team's project a git repository; `tar` and a SHA-256 tool are
  part of every supported system). Debian, Ubuntu: `sudo apt-get install -y curl ca-certificates git tmux`; Fedora:
  `sudo dnf install -y curl git tmux`; macOS: `brew install tmux` (Homebrew brings git with the Command Line Tools).
- Source road:
  - Debian, Ubuntu: `sudo apt-get install -y git curl ca-certificates build-essential pkg-config libssl-dev tmux xz-utils`
  - Fedora: `sudo dnf install -y git curl gcc make pkgconf-pkg-config openssl-devel tmux xz`
  - macOS: `xcode-select --install` (the compiler), then tmux with Homebrew: `brew install tmux`.

Then, as the person's own user (no sudo). Everything this install adds lives in a few places of its own, listed
in `~/.teammux-tools/added.txt` as it goes, so it can be removed (see Removing) and nothing of the person's is
overwritten. The two toolchain installers below (rustup and nodejs.org's archive) are this guide's own steps; an
agent CLI's install line (step 6) is a vendor's and is shown to the person first. None of them edits the person's
shell startup files.

First the install's own shell setup, `~/.teammux-tools/env.sh`: this install's tools first on the PATH, and every
variable step 1 names unset. **Begin every command from here to the end with `. ~/.teammux-tools/env.sh;`** (each
of your commands may run in a new shell); the blocks below do.

```bash
T=~/.teammux-tools; mkdir -p "$T/bin"; touch "$T/added.txt"
cat > "$T/env.sh" <<'EOF_ENV'
# The TeamMux install's shell (INSTALL.md step 2): its tools first, no inherited TeamMux routing or credential.
export PATH="$HOME/.teammux-tools/bin:$HOME/.teammux-tools/node/bin:$HOME/.cargo/bin:$PATH" COREPACK_ENABLE_DOWNLOAD_PROMPT=0
unset HOST PORT TOKEN TMUX_SOCKET TLS_CERT TLS_KEY SCROLLBACK DISCONNECT_GRACE_SECS KIRO_ENGINE AGENT_CAP
unset $(env | sed -n 's/^\(TMM_[A-Za-z0-9_]*\)=.*/\1/p')
# The config root tmm works on, and what THIS run may do there: ~/.teammux-tools/run is this run's decision (cleared
# in step 1, written in step 4, item 2 or 3): 'created <root>' (this run created its config, with 'listen <addr>', the
# address the person decided, as item 3 passed it to setup) or 'team <root>' (the team only, into a TeamMux of the person's). ~/.teammux-tools/created is the durable receipt of the roots this guide
# created, read only by Removing.
teammux_root() { tmm gateway status | sed -n 's/^config  *//p'; }
teammux_listen() { tmm gateway status | sed -n 's/^listen  *\([^ ]*\).*/\1/p'; }
# The recommended team's file: in the downloaded release (release road), or in the checkout (source road).
teammux_team_file() { read -r road base _ < ~/.teammux-tools/road; if [ "$road" = release ]; then echo "$HOME/.teammux-tools/release/${base##*/}/teams/dev.json"; else echo "$HOME/teammux/assets/teams/dev.json"; fi; }
teammux_created() { r=$(teammux_root); [ -n "$r" ] && grep -qsxF "created $r" ~/.teammux-tools/run && return 0; echo "NOT CREATED HERE: this run did not create $r; leave its gateway alone"; return 1; }
teammux_ours() { r=$(teammux_root); [ -n "$r" ] && grep -qsxF -e "created $r" -e "team $r" ~/.teammux-tools/run && return 0; echo "NOT OURS: this run neither created $r nor has the person's yes for it; nothing written"; return 1; }
teammux_receipt() { r=$(teammux_root); [ -n "$r" ] && grep -qsxF "$r" ~/.teammux-tools/created && return 0; echo "NOT INSTALLED HERE: this guide did not create $r; its service and config are the person's"; return 1; }
# Stop a detached gateway: the ONE process that owns the listen line's ADDRESS and port, once its command line is
# the gateway's; never by a name or a pattern, never with no owner or several. Called only behind a guard above.
teammux_stop_listener() {
  lst=$(teammux_listen); host=${lst%:*}; port=${lst##*:}; host=${host#[}; host=${host%]}
  case $host in *:*) addr="[$host]:$port";; *) addr="$host:$port";; esac; pids=
  if command -v ss >/dev/null; then pids=$(ss -ltnpH "sport = :$port" | awk -v a="$addr" '$4 == a' | grep -o 'pid=[0-9]*' | cut -d= -f2 | sort -u)
  elif command -v lsof >/dev/null; then pids=$(lsof -nP -iTCP@"$addr" -sTCP:LISTEN -t | sort -u); fi
  n=$(printf '%s\n' $pids | grep -c .); cmd=$( [ "$n" = 1 ] && ps -o command= -p "$pids")
  if [ "$n" = 1 ] && [ "$cmd" = "tmm gateway start --service" ]; then kill "$pids" && echo "stopped the gateway on $addr (pid $pids)"
  else echo "NOT STOPPED: $addr has $n owning processes, not one gateway of this install"; false; fi
}
EOF_ENV
. "$T/env.sh" && echo "env.sh written"
```

On the release road that is all of step 2: go on with step 3. On the source road, Rust, then Node and pnpm.

```bash
. ~/.teammux-tools/env.sh
T=~/.teammux-tools
# Rust (the server is written in it), only when there is none: minimal profile, about 600 MB, no shell files edited
if ! command -v cargo >/dev/null; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path && echo "rustup ~/.rustup ~/.cargo" >> "$T/added.txt"
fi
cargo --version
```

Node 22 or newer with its `corepack` (pnpm comes from it): keep the one already on the PATH when it has both;
otherwise download nodejs.org's own archive, which has both, into `~/.teammux-tools/node`. Run this as one block:

```bash
. ~/.teammux-tools/env.sh
T=~/.teammux-tools
if node -e 'process.exit(+process.versions.node.split(".")[0] >= 22 ? 0 : 1)' 2>/dev/null && command -v corepack >/dev/null; then
  echo "Node $(node --version) and its corepack are already on the PATH"
else
  os=$(uname -s | tr A-Z a-z); arch=$(uname -m); case $arch in x86_64) arch=x64;; aarch64) arch=arm64;; esac
  [ "$os" = darwin ] && ext=tar.gz || ext=tar.xz
  base=https://nodejs.org/dist/latest-v22.x
  curl -fsSL "$base/SHASUMS256.txt" -o /tmp/node-SHASUMS256.txt
  line=$(grep " node-v22[^ ]*-$os-$arch\.$ext\$" /tmp/node-SHASUMS256.txt | head -1); file=${line##* }; want=${line%% *}
  curl -fsSL "$base/$file" -o "/tmp/$file"
  got=$( (sha256sum "/tmp/$file" 2>/dev/null || shasum -a 256 "/tmp/$file") | cut -d' ' -f1)
  if [ -n "$want" ] && [ "$got" = "$want" ]; then
    mkdir -p "$T/node" && tar -xf "/tmp/$file" -C "$T/node" --strip-components=1 && rm "/tmp/$file" && echo "node $T/node" >> "$T/added.txt"
  else
    rm -f "/tmp/$file"; echo "NODE CHECKSUM MISMATCH: ${file:-no archive} want=${want:-none} got=${got:-none}"; false
  fi
fi
```

If that block printed a line starting `NODE CHECKSUM MISMATCH` (it then ends with a non-zero exit), the download is
not the one nodejs.org published: stop here and tell the person what you ran and that line. Do not go on to pnpm,
and do not try another address.

Then pnpm, the version the repository names (corepack ships with Node), into `~/.teammux-tools/bin`:

```bash
. ~/.teammux-tools/env.sh
corepack enable --install-directory ~/.teammux-tools/bin && echo "pnpm ~/.teammux-tools/bin" >> ~/.teammux-tools/added.txt
```

Success (source road): `. ~/.teammux-tools/env.sh; cargo --version; node --version; pnpm --version` prints three
versions (Node v22 or newer).

### 3. Get TeamMux

**The release road** (step 1 said `road: release`): download the release's `tmm` for this machine into a directory
THIS run creates, `~/.teammux-tools/release/<tag>/`, check it against the release's `SHA256SUMS` (fetched in step 1),
and only then unpack it there and link it:

```bash
. ~/.teammux-tools/env.sh
T=~/.teammux-tools; read -r road base asset sums < "$T/road"; tag=${base##*/}; dir="$T/release/$tag"
if [ "$road" != release ]; then echo "NOT THE RELEASE ROAD: step 1 chose ${road:-nothing}; take the source road below"; false
elif grep -qxF "release $dir" "$T/added.txt" 2>/dev/null; then
  if [ ! -d "$dir" ] || [ -L "$dir" ]; then why="$dir is not a directory"
  elif [ "$(readlink "$T/bin/tmm")" != "$dir/tmm" ]; then why="$T/bin/tmm is not a link to $dir/tmm"
  elif [ ! -f "$dir/tmm" ] || [ -L "$dir/tmm" ] || [ ! -x "$dir/tmm" ]; then why="$dir/tmm is not an executable file"
  elif [ "$(command -v tmm)" != "$T/bin/tmm" ]; then why="this shell's tmm is $(command -v tmm || echo none), not $T/bin/tmm"
  else why=; fi
  if [ -z "$why" ]; then echo "ALREADY INSTALLED: release $tag"; echo "$T/bin/tmm"
  else echo "BROKEN INSTALL: this guide's receipt names $dir, but $why; nothing was changed"; false; fi
elif [ -e "$dir" ] || [ -L "$dir" ] || [ -e "$T/bin/tmm" ] || [ -L "$T/bin/tmm" ]; then
  w=; { [ -e "$dir" ] || [ -L "$dir" ]; } && w="$dir is there"
  { [ -e "$T/bin/tmm" ] || [ -L "$T/bin/tmm" ]; } && w="${w:+$w, and }$T/bin/tmm is $(readlink "$T/bin/tmm" || echo a file)"
  echo "EARLIER INSTALL: $w; nothing was changed"; false
elif ! mkdir "$dir"; then echo "NOT CREATED: $dir"; false
elif ! { f=$(mktemp "$dir/download.XXXXXX") && curl -fsSL "$base/$asset" -o "$f"; }; then rm -rf "$dir"; echo "DOWNLOAD FAILED: $base/$asset"; false
else
  want=$(grep " $asset\$" "$sums" | cut -d' ' -f1)
  got=$( (sha256sum "$f" 2>/dev/null || shasum -a 256 "$f") | cut -d' ' -f1)
  if [ -n "$want" ] && [ "$got" = "$want" ]; then
    tar -xzf "$f" -C "$dir" && rm "$f" && echo "release $dir" >> "$T/added.txt" && ln -s "$dir/tmm" "$T/bin/tmm" && [ "$(command -v tmm)" = "$T/bin/tmm" ] && echo "$T/bin/tmm" && echo "road: release $tag"
  else
    rm -rf "$dir"; echo "RELEASE CHECKSUM MISMATCH: $asset want=${want:-none} got=${got:-none}"; false
  fi
fi
```

Success: it prints the `tmm` link (`/home/<user>/.teammux-tools/bin/tmm`, or `/Users/<user>/…`) and `road: release
<tag>` (or `ALREADY INSTALLED: release <tag>` and the link, when an earlier run of this guide installed this same
release: its receipt `release <that directory>` is in `added.txt`, written only after its own checksum check, and the
link points at that directory's `tmm`, a regular executable file: go on; a directory with no receipt is an `EARLIER
INSTALL`); the version is on the `build` line of `tmm gateway status` in step 4.

- `RELEASE CHECKSUM MISMATCH` (it then ends with a non-zero exit): the download is not the file the release
  published. Stop here and tell the person what you ran and that line. Do not build from source instead, do not try
  another address, and do not run the file.
- `BROKEN INSTALL`: this guide's receipt names the release directory, but one of the other conditions fails (the line
  says which: not a directory, the link points elsewhere, or its `tmm` is not an executable file, as after an
  interrupted clean-up). Nothing is changed or run. **PERSON (decision):** tell them the line; Removing (below) and
  this guide again is the clean way.
- `EARLIER INSTALL`: a release directory of this tag, or a `tmm` link, is already there (an earlier install, of this
  or another release, or something of the person's). This guide does not repoint, overwrite or update it, and does
  not update a release install. **PERSON (decision):** tell them what the line names; go on only as they say (using
  that `tmm` as it is), or stop.
- `DOWNLOAD FAILED`: the release could not be reached now; the directory this run made is removed. Record the source
  road (`. ~/.teammux-tools/env.sh; read -r road base _ < ~/.teammux-tools/road; rm -f ~/.teammux-tools/road; echo "source ${base##*/}" > ~/.teammux-tools/road`),
  do step 2's source part, then the source road below, and say so in step 8.

What the check proves, and what it does not: `SHA256SUMS` comes from the same release over HTTPS, so a damaged,
truncated or wrong download is caught; a compromised repository is not (the same write access serves this guide). A
re-run of this guide does not update a release install it made earlier: step 3 stops at it (`EARLIER INSTALL`), or
goes on when it is this same release (`ALREADY INSTALLED`). The macOS
`tmm` is ad-hoc signed and not notarised: fetched with `curl` as here it runs; downloaded in a browser, macOS says it
cannot check it for malicious software (`xattr -d com.apple.quarantine <the file>` lets it run). An Intel Mac has no
release `tmm`: step 1 takes the source road there.

**The source road** (step 1 said `road: source`): build it. Look first: `ls -A ~/teammux`. Nothing there: go on. A TeamMux checkout there (`git -C ~/teammux remote get-url
origin` names `maxlumo/teammux`): **PERSON (decision):** use it as it is, or update it (`git -C ~/teammux pull
--ff-only`); build in it only once they say which. Anything else at `~/teammux`: stop and ask; never build in a
directory this step did not just clone or the person chose.

Each command runs only if the one before it succeeded (a published guide clones its own release's tag):

```bash
. ~/.teammux-tools/env.sh
read -r road tag _ < ~/.teammux-tools/road; [ "$road" = source ] &&
git clone --depth 1 --branch "$tag" https://github.com/maxlumo/teammux.git ~/teammux && echo "checkout ~/teammux" >> ~/.teammux-tools/added.txt &&
cd ~/teammux && pnpm install --frozen-lockfile && pnpm run build:server &&
test -x src-tauri/target/release/tmm && echo built
```

Success: the block ends by printing `built`. (`tmm` has no `--version`, and its usage text exits 5: do not use either
as the check. The version is on the `build` line of `tmm gateway status` in step 4.) Measured on a clean Debian 13
container with 16 cores: about 2 minutes for the build and 2.1 GB of disk (toolchains included); a smaller machine
takes longer. If `pnpm run build:server` fails with a linker or `openssl` error, a package of step 2 is missing.

Only after the block above has printed `built` (the link needs the built `tmm`; do not run it beside the build), put
`tmm` on the PATH, in the install's own directory:

```bash
. ~/.teammux-tools/env.sh
ln -sfn ~/teammux/src-tauri/target/release/tmm ~/.teammux-tools/bin/tmm && command -v tmm
```

Success: it prints `/home/<user>/.teammux-tools/bin/tmm` (or `/Users/<user>/…` on a Mac).

### 4. Start the gateway, on this machine only

The gateway listens on one address. `127.0.0.1` means this machine only; any other address (`0.0.0.0` is every
network this machine is on) lets other computers try to log in. With no terminal `tmm` uses `0.0.0.0` unless the
config says otherwise, so the address is settled BEFORE the first start.

1. The variables step 1 named (an exported `HOST`, `PORT` or `TOKEN` would override the config; a `TMM_…` one would
   send `tmm` to another TeamMux) are unset in the install's shell, `~/.teammux-tools/env.sh`; the detached start
   below ignores them either way. Say which were set in step 8.
2. **New or existing, before anything is written.** A TeamMux may already live in the config root `tmm` names (an
   app opened before, an earlier install, or another TeamMux whose root an inherited `XDG_CONFIG_HOME` names). Its
   config, its address, its gateway and its data are the person's:

   ```bash
   . ~/.teammux-tools/env.sh
   root=$(teammux_root)
   if [ -z "$root" ]; then echo "NO ROOT: tmm gateway status names no config"; false
   elif [ -e "$root/config.toml" ] || tmm gateway status | grep -q '^gateway   answering'; then
     if grep -qsxF "$root" ~/.teammux-tools/created; then echo "EARLIER RUN: a TeamMux an earlier run of this guide started lives in $root"
     else echo "EXISTING: a TeamMux already lives in $root"; fi; false
   else echo "NEW: $root"; fi
   ```

   - `NEW: …`: go on with item 3. Only this path sets the address, starts the gateway or stops one: items 3 to 5
     act only on a config THIS run created.
   - Both other answers: that TeamMux is the person's. Write nothing to it and run no `tmm setup` and no `tmm gateway`
     command that starts, stops, installs or uninstalls anything. **PERSON (decision):** tell them the root, that a
     TeamMux already lives there (`EARLIER RUN`: one an earlier run of this guide started, as its receipt
     `~/.teammux-tools/created` says; and, if step 1 named `XDG_CONFIG_HOME`, that this variable chose that root),
     and ask which they want:
     - **The team in it, as it is:** record their yes and go on with step 5 (items 3 to 5 are skipped; its address,
       service and config stay as they are; if its gateway is not answering, starting it is theirs):
       `. ~/.teammux-tools/env.sh; { echo "team $(teammux_root)" > ~/.teammux-tools/run; } 2>/dev/null || { echo "NOT RECORDED: the tools directory cannot be written: stop"; false; }`.
     - **Leave it** (or no answer): stop.

     **PERSON**, if they want a clean install instead: that takes Removing (below), then moving or backing up the old
     configuration directory themselves, then this guide again. The guide never deletes, moves or rewrites a
     configuration directory.
3. **PERSON (decision)** first: ask whether a phone or another computer must reach this machine. With no answer, or
   no, the address is `127.0.0.1`; if yes, they name it (`0.0.0.0` for every network). Then set it with `tmm` itself
   (never edit `config.toml` by hand: `tmm` knows where it is and how it is written; it creates the file with a
   token, and never prints the token). The block records this run's decision (the fact every later write checks),
   the address it set (what item 5 checks the running gateway against), and the receipt Removing reads:

   ```bash
   . ~/.teammux-tools/env.sh
   addr=127.0.0.1   # the address the person decided: 127.0.0.1 unless they named another
   out=$(tmm setup --host "$addr" 2>&1); echo "$out"; tmm gateway status | grep -E '^(config|listen) '
   case $out in *'and a new token (not shown)'*) r=$(teammux_root); { printf 'created %s\nlisten %s\n' "$r" "$addr" > ~/.teammux-tools/run && echo "$r" >> ~/.teammux-tools/created; } 2>/dev/null || { echo "NOT RECORDED: the tools directory cannot be written: stop"; false; };; *) echo "NOT CREATED: stop"; false;; esac
   ```

   - `wrote … with host = "<addr>" and a new token (not shown)`: go on. Before the start the `listen` line is the
     configured one, `listen    127.0.0.1:9899 (configured; no running gateway of ours said where it listens)` for
     this machine only.
   - Anything else (`NOT CREATED`): a config appeared since item 2. Stop and tell the person; write nothing.
   - `NOT RECORDED` (here or at item 2): this run's decision could not be written. Stop and tell the person.
4. Start it:

   ```bash
   . ~/.teammux-tools/env.sh
   teammux_created && tmm gateway    # installs and starts the per-user service (systemd user unit / launchd agent)
   ```

   - `systemctl: No such file or directory`, or `Failed to connect to bus`: this machine has no systemd user manager
     (a container, some minimal servers). Start the gateway detached instead, the way the service starts it (it
     reads the config file only, never `HOST`, `PORT` or `TOKEN`):
     `. ~/.teammux-tools/env.sh; teammux_created && setsid -f tmm gateway start --service > ~/.teammux-tools/gateway.log 2>&1 < /dev/null`.
     (Not in a tmux session of its own: the gateway lists every tmux session as a project.) It does not start again
     by itself after a reboot; say so in step 8.
   - **PERSON (sudo), Linux without a desktop login:** to keep the gateway running after the person logs out and
     start it at boot: `sudo loginctl enable-linger $USER` (then add `linger` to `~/.teammux-tools/added.txt`).
5. **Check where the running gateway listens.** Once a gateway of ours answers, the `listen` line of
   `tmm gateway status` is that gateway's own answer for the address its listener bound, compared by tmm with the
   config (an address in any spelling; IPv6 written `[::1]:9899`). A line with nothing after the address but an
   optional ` (TLS)` means it bound exactly what the config names:

   ```bash
   . ~/.teammux-tools/env.sh
   st=$(tmm gateway status); printf '%s\n' "$st" | grep -E '^(gateway|listen) '
   got=$(printf '%s\n' "$st" | sed -n 's/^listen  *\([^ ]*\).*/\1/p'); want=$(sed -n 's/^listen //p' ~/.teammux-tools/run 2>/dev/null)
   if printf '%s\n' "$st" | grep -q '^gateway   answering' && printf '%s\n' "$st" | grep -Eq '^listen    [^ ]+( \(TLS\))?$' &&
     [ -n "$want" ] && case $want in *:*) [ "${got%:*}" = "[$want]" ];; *) [ "${got%:*}" = "$want" ];; esac
   then echo "BOUND: $got"; else echo "NOT CONFIRMED: see the lines above; this run set ${want:-nothing}"; false; fi
   ```

   Success for this machine only: `BOUND: 127.0.0.1:9899`: the gateway answers, it bound what the config names
   (address and port: the line has no tail), and that address is the one THIS run set in item 3 (the `addr` the
   person decided, recorded in `~/.teammux-tools/run` as it was passed to setup; compared as text, an IPv6 address
   in brackets as tmm prints it), not whatever the file says now. `NOT CONFIRMED` means the gateway does
   not answer, or bound another address than the config names (the line then says both), or the config no longer
   names the address this run set, or the address was written in an unusual spelling (`0:0:0:0:0:0:0:1` for `::1`:
   give setup the usual form, `127.0.0.1`, `::1`, `0.0.0.0`, `::` or the dotted address): stop.
   **On any other address than the one the person decided: stop the gateway and tell the person**; go no further.
   Only the gateway this run created is stopped (`teammux_created` checks it). The service:
   `. ~/.teammux-tools/env.sh; teammux_created && tmm gateway uninstall`. The detached one: by the one process that
   owns THIS install's listener, its ADDRESS and port as the `listen` line says, and only once its command line
   reads `tmm gateway start --service`; never by a name or a pattern, and never when the listener has no owner or
   more than one (another gateway of the same person may listen on the same port at another address). `env.sh`'s
   `teammux_stop_listener` does exactly that:

   ```bash
   . ~/.teammux-tools/env.sh
   teammux_created && teammux_stop_listener
   ```

   After `stopped …`, run the check above again: it says `gateway   not running`. After `NOT STOPPED` or
   `NOT CREATED HERE`, signal nothing: tell the person what the check showed.
6. Never run `tmm gateway status --show-token` yourself: it prints the login token. Step 8 hands that to the person.

### 5. A project for the team

First make sure a plain `tmm` reaches THIS install, not another TeamMux, before anything is written. `tmm prompt
path` asks the gateway `tmm` reaches where its config lives; `tmm gateway status` says where this install's is:

```bash
. ~/.teammux-tools/env.sh
here=$(tmm gateway status | sed -n 's/^config  *//p'); there=$(tmm prompt path)
if [ -n "$here" ] && [ "$there" = "$here/AGENTS.md" ]; then echo "tmm reaches this install"
else echo "NOT THIS INSTALL: tmm reaches the gateway of ${there:-nothing}, this install is $here"; false; fi
```

On `NOT THIS INSTALL`: stop and tell the person; write nothing (no project, no team).

Every block that writes (a project, a team, agents, a message) begins with `teammux_ours &&`: it goes on only in
the config root this run created (step 4, item 3) or the person accepted (item 2). On `NOT OURS`: stop and tell
the person; write nothing.

The team works in one directory. Use the one the person names, or create `~/projects/first`:

```bash
. ~/.teammux-tools/env.sh
teammux_ours && mkdir -p ~/projects/first && git -C ~/projects/first init -q &&
tmm project create ~/projects/first --name first && echo "project first $(teammux_root)" >> ~/.teammux-tools/added.txt &&
tmm project up first
```

Success: `tmm project list` lists `first`. `tmm project up` also starts the tmux server the next step reads.

### 6. The agent CLIs

```bash
. ~/.teammux-tools/env.sh
tmm agent backends
```

It lists the eight agent CLIs TeamMux can run (kiro, claude, codex, grok, omp, kimi, dsh, pi), each with a state and
the next step. **Ready** (and **answered**) means usable for a new agent, with the reason it gives.

- Your own CLI is likely installed already: if its row is not ready, its line says why (often a sign-in).
- Install or sign in only with the person. An install line is a vendor's script: show it and run it only when they
  say yes. **PERSON:** a sign-in (the CLI's own login, which may open a browser) or an API key. For dsh and kiro the
  key can be set without showing it to you: the person runs `tmm agent backends set <backend> <NAME>` in their own
  terminal and types it there.
- The agents do not run in your shell: they get the person's LOGIN environment (what a new login shell sets up). A
  provider key or base URL that only your own process has (exported by hand, or passed to you) does not reach them;
  `tmm agent backends` then names it as not set. **PERSON:** it belongs in their login shell's startup file
  (`~/.profile`, `~/.zprofile` or the file their shell reads at login), written by them, never by you. Measured in
  the install rig: a key in the installing agent's environment only, and every agent of the team stopped at "No
  API key found".
- Run `tmm agent backends` again after each change. Continue when at least one row is ready, or when your own
  CLI's row is `unverified` (step 7, rule 1: you are running on it, so it works for you; the first answer in step 7
  proves whether it works for an agent the gateway starts).

### 7. The team

The recommended team is a file, `. ~/.teammux-tools/env.sh; teammux_team_file` names it (in the downloaded release,
or `~/teammux/assets/teams/dev.json` on the source road): four members, `leader`, `builder`, `validator` and
`reviewer`, with their roles written. Each member's `base` (which CLI it runs on) and `model` are
left empty for you to fill from this machine's answer.

**The rule for each member's CLI**, from `tmm agent backends --output json`: use the rows whose `state` is `ready`
or `answered`, and your own CLI when its row is `unverified` (rule 1: you are running on it, so it works for you; the
first answer at the end of this step proves whether it works for an agent the gateway starts):

1. Your own CLI first, if it is ready, and also if its state is `unverified`: you are running on it, so it works
   for you (measured: pi's row said `unverified` while pi ran the install). Whether it works for an agent the
   gateway starts is proved only by the first answer at the end of this step: those agents get the person's login
   environment, not yours. If no answer comes, the usual cause is a key that lives only in your own environment (step 6). Say so
   in step 8.
2. With two or more ready: `leader` and `builder` on one, `validator` and `reviewer` on another, so the checking is
   done by a different model. Prefer your own, then the rest in the order the server lists them.
3. With exactly one ready: all four on it.
4. With none ready: stop. Show the person the next step of each installed CLI (step 6) and wait.
5. kiro last: until a known issue is fixed (a new kiro agent stops at kiro's own "Switch to V3 / Keep V2" question),
   use kiro only when it is the only ready one, and then tell the person to answer that question once in each kiro
   agent's pane.

**Models:** leave `model` empty (the CLI's own default) unless `tmm agent backends --models` lists that CLI's models
and you know one of them is clearly the most capable for `leader` and `reviewer`; then name it there.

A member's `base` is the name of that CLI's default agent (`kiro`, `claude`, `codex`, `grok`, `omp`, `kimi`, `dsh`,
`pi`). Copy the team file to `~/.teammux-tools/dev-team.json`, fill each member's `base` (and `model`) in that copy,
and save it (`tmm` reads the file itself), unless a team named `dev` already exists (`tmm teams list`): then
do not overwrite it; ask the person.

```bash
. ~/.teammux-tools/env.sh
# ~/.teammux-tools/dev-team.json: a copy of the file teammux_team_file names, each member's base (and model) filled in
teammux_ours && tmm teams save --name dev --file ~/.teammux-tools/dev-team.json &&
tmm spawn --team dev --project first
tmm agent list --project first
```

Success: `tmm agent list` shows the four, each `idle` or `working` within a minute or two.

Then the first answer:

```bash
. ~/.teammux-tools/env.sh
teammux_ours && tmm send "@leader Say hello in one line: who you are and which CLI you run on." --project first
sleep 60; tmm log --project first --limit 5
```

Success: the log has a line from `leader`. If it has none after a few minutes, `tmm agent list` says each agent's
state; a CLI waiting on a question of its own shows there, and the person can answer it in the app.

### 8. Tell the person

In your chat, tell the person, in this order:

- **Where:** the address `tmm ui` prints (a browser on this machine opens it; `tmm ui --open` does it here).
- **The road:** a release (its tag, from step 3's `road: release …`) or a build from source, and step 1's reason.
- **The login token:** do not read it yourself. Ask them to run `tmm gateway status --show-token` in their own
  terminal and paste it into the app or browser page when it asks.
- **The team:** each member, the CLI and model you chose, and why (the rule above), and the leader's first answer.
- **The phone:** in the TeamMux app, add a server with this machine's address, port 9899 and the token. That works
  only if they chose a listen address other than `127.0.0.1` in step 4. The phone app itself is not distributed
  from this repository.
- **Where it listens:** the address the person decided in step 4 and the `BOUND` address the running gateway gave.
- **An existing TeamMux:** if step 4 found one, its root, and that the team went into it at their yes (its
  address, service and config were left as they were).
- **Inherited variables:** the names step 1 found set (never their values), and that the install ran with them
  unset; a `TMM_…` one means you yourself run inside another TeamMux.
- **Their PATH:** `tmm` is in `~/.teammux-tools/bin` (Node and pnpm, if this install added them, are in
  `~/.teammux-tools`, Rust in `~/.cargo/bin`); give them the line to add to their shell's startup file
  (`export PATH="$HOME/.teammux-tools/bin:$HOME/.teammux-tools/node/bin:$HOME/.cargo/bin:$PATH"`), and do not edit
  it yourself.
- **What you did not do:** every PERSON step that is still open.

## For a person

Everything above works by hand too. The parts below are only for a person.

### macOS from the DMG

You need tmux (`brew install tmux`). The app is not signed or notarized yet: the first time, macOS refuses to open it. Right-click it in Finder → **Open** → **Open**, or run `xattr -dr com.apple.quarantine /Applications/TeamMux.app`.

Install the gateway first, then open the app. The other way round, the app starts its own server on the gateway's port, and `tmm gateway` refuses to start next to it.

1. Open the DMG and drag **TeamMux.app** into `/Applications` (or `~/Applications`). Use it from there: the gateway service records the path of the `tmm` inside the app, and a path on the mounted DMG, or a temporary copy macOS made on a first launch from the DMG, disappears.
2. Make the bundled `tmm` reachable:

   ```bash
   mkdir -p ~/.local/bin
   ln -s /Applications/TeamMux.app/Contents/MacOS/tmm ~/.local/bin/tmm   # ~/.local/bin must be on your PATH
   ```

3. Start the gateway:

   ```bash
   tmm gateway
   ```

   With no `config.toml` yet (in `~/.config/teammux/` (an install made before the rename keeps `~/.config/tmux-mobile/`)) it asks a few questions (port, listen address, tmux socket, optional TLS) and writes it; `tmm setup` runs the same questions again later. It then installs and starts the launchd agent `cc.voka.tmux-mobile`, which starts at login. `tmm gateway status` shows it and prints the connect hint; `tmm ui --open` opens the web UI the gateway serves.

4. Open the app. At start it checks for this machine's gateway (the same check `tmm gateway status` makes: a login with your token, answered with this machine's id):
   - the gateway answers → the app uses it and starts no server of its own;
   - nothing is listening → the app starts its own server, which stops when you quit the app;
   - something else holds the port → the app starts nothing and says why on the connect page.

   The server card on the left rail shows which, on its **This computer** line. Quitting the app never stops the gateway.

**If you opened the app first**, it is running its own server on that port. Quit the app (⌘Q; its server stops with it), then run `tmm gateway`, then open the app again. Its first launch already wrote `config.toml` with a token, so `tmm gateway` asks nothing; run `tmm setup` first if you want to change the port or listen address.

**What was tested.** The reuse and the embedded fallback were checked on an Apple-silicon Mac (macOS 27) by launching the app binary with an explicit environment. A double-click from Finder starts the app with launchd's PATH, not your shell's; the app itself needs none, but tmux has to be reachable for the server, and the gateway service sets its own PATH. Starting from Finder has not been verified end to end.

After moving the app, run `tmm gateway install --replace` with the new `tmm`: the installed service names the old path, so to the new `tmm` it is not its own and a plain `tmm gateway` refuses it.

**Moving from an older app name: `TmuxMobile.app` (the rename to Teammux, board #472), `Teammux.app`, or `Teammax.app` (the name from board #196 until it was taken back to TeamMux, board #205).** The app's name changed with the project; its bundle id did not (`com.tmuxmobile.dev`). The new DMG installs `TeamMux.app` BESIDE a `Teammax.app` or `TmuxMobile.app`. `TeamMux.app` and `Teammux.app` differ only by case, and a default macOS volume does not tell names apart by case, so Finder offers to REPLACE a `Teammux.app` instead of installing beside it (inferred from the file system, not measured on a Mac): the service's path then names the new app's `tmm` already, but step 3 is still the check. macOS sees one app identity, so the saved servers and tokens are shared; quit the old app before opening the new one (two copies of the same app is not a state this was tested in). The gateway service records the path of the `tmm` it runs, so after the move it still points into the OLD bundle. Do these in order, yourself; nothing in the app does them:

1. Re-point the symlink, but look before you overwrite it (`ln -sfn` replaces any file or link of that name). First check that `/Applications/TeamMux.app/Contents/MacOS/tmm` exists, then read `~/.local/bin/tmm` with `ls -l` and `readlink`:
   - missing: create it with `ln -s /Applications/TeamMux.app/Contents/MacOS/tmm ~/.local/bin/tmm`;
   - a link into `TeamMux.app`: it is already right; keep it;
   - a link into `TmuxMobile.app` or `Teammax.app` (distinct older bundles): replace it with `ln -sfn /Applications/TeamMux.app/Contents/MacOS/tmm ~/.local/bin/tmm`;
   - a link into `Teammux.app`: on a case-insensitive volume (the macOS default) that path names the SAME folder as `TeamMux.app`, so after the replace above it already points at the new app; check with `ls -id /Applications/Teammux.app /Applications/TeamMux.app` (one inode number means one folder) and keep it, or re-point it to the `TeamMux.app` spelling for clarity. Two different numbers (a case-sensitive volume) mean a distinct old bundle: replace the link as above;
   - a regular file, or a link to anywhere else: stop. It is not ours to overwrite; back it up or keep it, your call.

   A bare `tmm` may otherwise still run the old bundle's binary, and `install` records the path of the binary that is running.
2. Install with the full path, not a bare `tmm`: `/Applications/TeamMux.app/Contents/MacOS/tmm gateway install --replace`.
3. Check that the service names the new path (the `ProgramArguments` of `~/Library/LaunchAgents/cc.voka.tmux-mobile.plist`) and that `/Applications/TeamMux.app/Contents/MacOS/tmm gateway status` (the same full path, so another `tmm` earlier on your PATH cannot answer for it) says the gateway answers, with the new build on its `build` line (the version and commit the new app's About shows).
4. Only then delete an old app, and only a distinct older bundle you have confirmed: `TmuxMobile.app` or `Teammax.app`. Never delete `TeamMux.app`, and never delete anything by the spelling `Teammux.app`: on a case-insensitive volume (the macOS default; measured on the owner's Mac mini, case-insensitive APFS, 2026-12-07) that name IS the new app. A new app that connects to the old, still running gateway does not mean the gateway was updated.

On Android the new APK upgrades the installed app in place (same application id and signing key; only the launcher label changes), so nothing is entered again. None of this was run on a Mac or a phone.

### Linux by hand

Steps 2 to 4 above: build the server and `tmm` (`pnpm run build:server`: the web UI is embedded), put
`src-tauri/target/release/tmm` on your PATH and run `tmm gateway`. It installs a systemd user unit,
`tmux-mobile-gateway.service`. On a headless machine, `loginctl enable-linger <user>` lets it start at boot.
To remove it: `tmm gateway uninstall` (the configuration stays; see Removing).

A machine that develops TeamMux itself moves its backend to the gateway with the runbook in
[development.md § Switching a dev host to the gateway](docs/conventions/development.md#switching-a-dev-host-to-the-gateway).

## Removing

An agent removes the service and the gateway only of an install this guide created (the receipt
`~/.teammux-tools/created` names its config root; `teammux_receipt` checks it). If step 4 found an existing TeamMux
and only the team was added to it (`NOT INSTALLED HERE` below), its service, its gateway and its configuration are
the person's: leave them, and remove only what `~/.teammux-tools/added.txt` lists.

```bash
. ~/.teammux-tools/env.sh
teammux_receipt && tmm gateway uninstall   # stops and removes the service
```

A detached gateway (step 4, item 4 without systemd): `. ~/.teammux-tools/env.sh; teammux_receipt && teammux_stop_listener`.

An install made by hand, without this guide (no `~/.teammux-tools`): `tmm gateway uninstall`.

The configuration stays in its directory (`~/.config/teammux/` (an install made before the rename keeps `~/.config/tmux-mobile/`); it holds the login token). An install an agent ran from this guide also added what `~/.teammux-tools/added.txt` lists, each removable by the person:

- `checkout ~/teammux`: the source and its build (`rm -rf ~/teammux`);
- `release ~/.teammux-tools/release/<tag>`, `node`, `pnpm`, the `tmm` link and the logs: `~/.teammux-tools`
  (`rm -rf ~/.teammux-tools`);
- `rustup ~/.rustup ~/.cargo`: Rust, only when this install added it (`rustup self uninstall`);
- `linger`: `sudo loginctl disable-linger $USER`;
- the team's project directory (`~/projects/first` unless the person named another) and its project
  (`. ~/.teammux-tools/env.sh; grep -qxF "project first $(teammux_root)" ~/.teammux-tools/added.txt && tmm project delete first`,
  only when `added.txt` lists it, before the gateway is removed).

The design behind every step is in [tmm-cli.md § The gateway](docs/design-docs/features/tmm-cli.md#the-gateway-tmm-gateway-board-323).
