// Board #285, step B (ruling 285-6 as amended, order (b)): the rows of long-echo's inert work that need no built
// binary (the store query's row is Rust: long_echo_store_tests, ruling 285-9). They live here, apart from
// scripts/live-docker.test.ts. Each row runs the tool's OWN text (the sourced shell files and the programs their
// heredocs hold) and asserts what the TOOL prints.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type Server, type Socket } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const lib = readFileSync(join(repoRoot, 'docker/live/long-echo-lib.sh'), 'utf8');
const ends = readFileSync(join(repoRoot, 'docker/live/long-echo-b.sh'), 'utf8');
/** One function of a shell file as it stands: a one-line definition, or its lines up to its closing brace. */
const fn = (text: string, name: string) => {
  const one = text.split('\n').find((l) => l.startsWith(`  ${name}() {`));
  if (one?.trimEnd().endsWith('}')) return one;
  const at = text.indexOf(`  ${name}() {\n`);
  assert.ok(at >= 0, name);
  return text.slice(at, text.indexOf('\n  }\n', at) + 4);
};
/** The program a heredoc of a shell file holds, written as the container writes it. */
const heredoc = (text: string, name: string, dir: string) => {
  const head = `cat > /work/le/${name} <<'JS'\n`;
  const at = text.indexOf(head);
  assert.ok(at >= 0, name);
  const file = join(dir, name);
  writeFileSync(file, text.slice(at + head.length, text.indexOf('\nJS\n', at)));
  return file;
};

/** What a stand-in gateway was asked, in order: each request's method and params. */
type Asked = { method: string; params: Record<string, unknown> };
/** A stand-in for the gateway's WebSocket door (RFC 6455, text frames only, as much as the tool's client uses): it
 * greets, takes the auth, and answers each request by `answer` (true: ok; false: an error), recording each. */
const gateway = (answer: (a: Asked, n: number) => boolean, onAsked: (a: Asked) => void = () => {}) => new Promise<{ port: number; asked: Asked[]; close: () => Promise<void> }>((resolve) => {
  const asked: Asked[] = [];
  const socks = new Set<Socket>();
  const send = (s: Socket, obj: unknown) => {
    const data = Buffer.from(JSON.stringify(obj));
    const head = data.length < 126 ? Buffer.from([0x81, data.length]) : data.length < 65536 ? Buffer.from([0x81, 126, data.length >> 8, data.length & 255]) : (() => { const h = Buffer.alloc(10); h[0] = 0x81; h[1] = 127; h.writeBigUInt64BE(BigInt(data.length), 2); return h; })();
    s.write(Buffer.concat([head, data]));
  };
  const server: Server = createServer((s) => {
    socks.add(s);
    s.on('close', () => socks.delete(s));
    let buf = Buffer.alloc(0); let open = false;
    s.on('data', (c) => {
      buf = Buffer.concat([buf, c]);
      if (!open) {
        const end = buf.indexOf('\r\n\r\n');
        if (end < 0) return;
        const key = /sec-websocket-key: *(\S+)/iu.exec(buf.subarray(0, end).toString())?.[1] ?? '';
        const accept = createHash('sha1').update(`${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest('base64');
        s.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
        buf = buf.subarray(end + 4); open = true;
        send(s, { greeting: 'stand-in' });
      }
      for (;;) {
        if (buf.length < 2) return;
        const op = buf[0] & 15; let len = buf[1] & 127; let at = 2;
        if (len === 126) { if (buf.length < 4) return; len = buf.readUInt16BE(2); at = 4; } else if (len === 127) { if (buf.length < 10) return; len = Number(buf.readBigUInt64BE(2)); at = 10; }
        if (buf.length < at + 4 + len) return;
        const mask = buf.subarray(at, at + 4);
        const data = Buffer.from(buf.subarray(at + 4, at + 4 + len).map((b, i) => b ^ mask[i % 4]));
        buf = buf.subarray(at + 4 + len);
        if (op === 8) { s.end(); return; }
        if (op !== 1) continue;
        const m = JSON.parse(data.toString());
        if (m.method === 'auth') { send(s, { id: m.id, result: { authenticated: m.params?.token === 'le285-inert-token' } }); continue; }
        const a = { method: m.method, params: m.params };
        asked.push(a);
        onAsked(a);
        send(s, answer(a, asked.length) ? { id: m.id, result: { ok: true } } : { id: m.id, error: { code: -1, message: 'refused by the stand-in' } });
      }
    });
  });
  server.listen(0, '127.0.0.1', () => resolve({
    port: (server.address() as { port: number }).port,
    asked,
    close: () => new Promise<void>((r) => { for (const s of socks) s.destroy(); server.close(() => r()); }),
  }));
});
/** A child run WITHOUT blocking this process (the stand-in gateway answers meanwhile): its stdout and exit code. */
const run = (cmd: string, args: string[], env: Record<string, string> = {}) => new Promise<{ out: string; err: string; code: number | null }>((resolve) => {
  const c = spawn(cmd, args, { env: { ...process.env, ...env } });
  let out = ''; let err = '';
  c.stdout.on('data', (d) => { out += d; });
  c.stderr.on('data', (d) => { err += d; });
  c.on('close', (code) => resolve({ out, err, code }));
});
const config = (dir: string, port: number) => writeFileSync(join(dir, 'config.toml'), `host = "127.0.0.1"\nport = ${port}\ntoken = "le285-inert-token"\n`);

// (2) THE TOOL-TYPED MODE's typing program (ruling 285-6 (5)): one connection, the product's own RPCs only, one closed
// answer line. The stand-in gateway records what it was asked: the paste road is paste_text with exactly the file's
// bytes, then send_keys Enter (the named key, no literal flag); the keys road is send_keys with the literal flag in
// stretches of at most 16,000 bytes, never cutting a character, that join to exactly the file's bytes, then the Enter.
// A refused step ends the road there (nothing after it is asked), and the line names the step, never the product's
// text; a door it cannot reach, a config it cannot read or a target that is not a pane id: 'unreachable'.
test('(2) the tool types through the product\'s paste_text and send_keys RPCs only, and says one closed line (#285)', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-type-'));
  try {
    const type = heredoc(ends, 'type.mjs', dir);
    const file = join(dir, 'line.tool');
    const enter = { method: 'send_keys', params: { target: '%7', keys: 'Enter' } };
    {
      const g = await gateway(() => true);
      config(dir, g.port);
      writeFileSync(file, 'LE279-codex-1500-paste-t03 t03n00001 t03n00002');
      const r = await run(process.execPath, [type, 'paste', dir, '%7', file]);
      await g.close();
      assert.deepEqual([r.out, r.code], ['typed paste\n', 0], r.err);
      assert.deepEqual(g.asked, [{ method: 'paste_text', params: { target: '%7', text: 'LE279-codex-1500-paste-t03 t03n00001 t03n00002' } }, enter]);
    }
    {
      // 40,000 bytes, with a three-byte U+FF20 across the first 16,000-byte point: the first stretch ends before it.
      const text = `${'a'.repeat(15999)}\uff20${'b'.repeat(23998)}`;
      assert.equal(Buffer.byteLength(text), 40000);
      writeFileSync(file, text);
      const g = await gateway(() => true);
      config(dir, g.port);
      const r = await run(process.execPath, [type, 'keys', dir, '%7', file]);
      await g.close();
      assert.deepEqual([r.out, r.code], ['typed keys 3\n', 0], r.err);
      const keys = g.asked.slice(0, -1);
      assert.deepEqual(keys.map((a) => [a.method, a.params.target, a.params.literal]), [['send_keys', '%7', true], ['send_keys', '%7', true], ['send_keys', '%7', true]]);
      assert.deepEqual(keys.map((a) => Buffer.byteLength(a.params.keys as string)), [15999, 16000, 8001]);
      assert.equal(keys.map((a) => a.params.keys).join(''), text, 'the stretches join to the bytes sent');
      assert.deepEqual(g.asked.at(-1), enter);
    }
    {
      // Ruling 285-13 (2): a body where the cut and the arithmetic DIFFER: 32,000 bytes with U+FF20 across the 16,000
      // point. The cut gives 15,999, 16,000 and 1 bytes: three stretches, where 32,000 / 16,000 is two. The program's
      // plan says three and the keys road types three.
      const text = `${'a'.repeat(15999)}\uff20${'b'.repeat(15998)}`;
      assert.equal(Buffer.byteLength(text), 32000);
      writeFileSync(file, text);
      const plan = await run(process.execPath, [type, 'plan', file]);
      assert.deepEqual([plan.out, plan.code], ['3\n', 0], 'the plan is the cut, not the arithmetic');
      const g = await gateway(() => true);
      config(dir, g.port);
      const r = await run(process.execPath, [type, 'keys', dir, '%7', file]);
      await g.close();
      assert.deepEqual([r.out, r.code], ['typed keys 3\n', 0], r.err);
      assert.deepEqual(g.asked.slice(0, -1).map((a) => Buffer.byteLength(a.params.keys as string)), [15999, 16000, 1]);
      // The cell's own rule (tool_type, cut out of the file) over the real plan: the plan's count is the receipt; the
      // arithmetic count is the typing program ending without its line.
      const answer = async (line: string) => {
        const stub = join(dir, 'answer.mjs');
        writeFileSync(stub, `import { execFileSync } from 'node:child_process';\nif (process.argv[2] === 'plan') { process.stdout.write(execFileSync(process.execPath, [${JSON.stringify(type)}, 'plan', process.argv[3]])); process.exit(0); }\nprocess.stdout.write(${JSON.stringify(`${line}\n`)});\n`);
        const sh = `${fn(ends, 'tool_type').replaceAll('/work/le/type.mjs', stub)}\ncfg=${dir}; r=0; tool_type keys %7 ${file} || r=$?; echo "$r $PLANNED $TYPED"`;
        return (await run('bash', ['-c', sh])).out.trim();
      };
      assert.equal(await answer('typed keys 3'), '0 3 typed keys 3');
      assert.equal(await answer('typed keys 2'), '2 3 the typing program ended without its line (exit 0)');
      assert.equal(g.asked.slice(0, -1).map((a) => a.params.keys).join(''), text, 'the stretches join to the bytes sent');
    }
    {
      // The product refuses the second stretch: the road ends there, no Enter is asked.
      writeFileSync(file, 'c'.repeat(20000));
      const g = await gateway((_, n) => n !== 2);
      config(dir, g.port);
      const r = await run(process.execPath, [type, 'keys', dir, '%7', file]);
      await g.close();
      assert.deepEqual([r.out, r.code], ['refused 2 of 3\n', 1], r.err);
      assert.equal(g.asked.length, 2);
      assert.ok(!r.out.includes('stand-in'), 'never the product\'s text');
    }
    {
      const g = await gateway(() => true);
      config(dir, g.port);
      const r = await run(process.execPath, [type, 'enter', dir, '%7']);
      const bad = await run(process.execPath, [type, 'paste', dir, 'live:1', file]);
      await g.close();
      assert.deepEqual([r.out, r.code, g.asked], ['typed enter\n', 0, [enter]]);
      assert.deepEqual([bad.out, bad.code], ['unreachable\n', 2], 'a target that is not a pane id types nothing');
      assert.equal(g.asked.length, 1);
      // The door gone (the stand-in closed): unreachable.
      const gone = await run(process.execPath, [type, 'enter', dir, '%7']);
      assert.deepEqual([gone.out, gone.code], ['unreachable\n', 2]);
      rmSync(join(dir, 'config.toml'));
      const none = await run(process.execPath, [type, 'enter', dir, '%7']);
      assert.deepEqual([none.out, none.code], ['unreachable\n', 2], 'no config');
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

/** The stand-in CLI behind the stand-in gateway: which Enter makes it submit what was typed (its hook writes the prompt
 * into the tap, and the product's 'via: local' row into the store, cut as the product cuts; `noRow`: the tap only, the
 * product not yet; `end`: the turn's end row the product writes after it, `endWin` in another window, `endFirst` BEFORE
 * the prompt row; `after`: later rows of the window, each 'prompt' (a later prompt, tapped too) or an end word), and
 * what else the row's run changes (`dies`: the typing program ends with no line; `stub`: a typing program
 * that answers this line and exit, its plan `plan`). */
type Cli = { echoAt?: number; refuse?: boolean; mode?: string[]; room?: string; noRow?: boolean; dies?: boolean; end?: string; endWin?: string; endFirst?: boolean; after?: string[]; stub?: { line: string; code: number; plan?: string }; during?: boolean };
/** ONE tool-typed cell as the driver runs it (tool_cell, cut out of long-echo-b.sh, over the lib's own readers, wait,
 * pace and print lines), the real typing program against the stand-in gateway. THE CLOCK IS THE ROW'S: SECONDS is an
 * ordinary variable and the shell's sleep a function that steps it by one, as the wait rows do; the windows are 3 s
 * here. Returns the TOOL'S printed lines and what the gateway was asked. */
const drive = async (cli: Cli, road: string) => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-cell-'));
  try {
    const le = join(dir, 'le');
    const tap = join(dir, 'tap');
    mkdirSync(le); mkdirSync(tap);
    heredoc(lib, 'long-echo.mjs', le);
    heredoc(ends, 'type.mjs', le);
    if (cli.dies) writeFileSync(join(le, 'type.mjs'), 'process.exit(1);\n');
    if (cli.stub) writeFileSync(join(le, 'type.mjs'), `if (process.argv[2] === 'plan') { process.stdout.write(${JSON.stringify(`${cli.stub.plan ?? '1'}\n`)}); process.exit(0); }\nprocess.stdout.write(${JSON.stringify(`${cli.stub.line}\n`)}); process.exit(${cli.stub.code});\n`);
    const helper = join(dir, 'helper');
    writeFileSync(helper, 'x # long-echo tap\n');
    const { DatabaseSync } = await import('node:sqlite');
    const db = new DatabaseSync(join(dir, 'state.db'));
    db.exec('CREATE TABLE activity (id INTEGER PRIMARY KEY, win TEXT, kind TEXT, text TEXT, via TEXT)');
    db.close();
    let typed = ''; let enters = 0;
    const submit = () => {
      writeFileSync(join(tap, `${Date.now()}-${enters}.json`), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: typed }));
      if (cli.noRow) return;
      const st = new DatabaseSync(join(dir, 'state.db'));
      const c = [...typed];
      const end = () => { if (cli.end) st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run(cli.endWin ?? 'lecodex2', 'notif', cli.end, ''); };
      if (cli.endFirst) end();
      st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'prompt', c.length > 1024 ? `${c.slice(0, 1024).join('')}\u2026` : typed, 'local');
      if (!cli.endFirst) end();
      for (const [k, x] of (cli.after ?? []).entries()) {
        if (x !== 'prompt') { st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'notif', x, ''); continue; }
        // A later prompt of the window (the CLI's own, say): its hook's payload in the tap, its row in the store.
        writeFileSync(join(tap, `later-${k}.json`), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `a later prompt ${k}` }));
        st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'prompt', `a later prompt ${k}`, 'local');
      }
      st.close();
    };
    const g = await gateway(() => !cli.refuse, (a) => {
      if (a.method === 'paste_text') typed = a.params.text as string;
      if (a.method === 'send_keys' && a.params.literal) typed += a.params.keys as string;
      if (a.method === 'send_keys' && a.params.keys === 'Enter') {
        enters += 1;
        if (enters === cli.echoAt) submit();
      }
    });
    config(dir, g.port);
    // A later prompt of the window written DURING the room's read, after the wait on the turn's end and before the
    // final snapshot (validator's interleaving on acf7d010): its payload in the tap, its row in the store.
    if (cli.during) writeFileSync(join(dir, 'during.js'), `const fs = require('node:fs'); const { DatabaseSync } = require('node:sqlite');
fs.writeFileSync(${JSON.stringify(join(tap, 'during.json'))}, JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: 'a prompt during the read' }));
new DatabaseSync(${JSON.stringify(join(dir, 'state.db'))}).prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'prompt', 'a prompt during the read', 'local');`);
    const modes = cli.mode ?? ['0'];
    writeFileSync(join(dir, 'modes'), `${modes.join('\n')}\n`);
    const shell = ['ok', 'num', 'idle', 'await', 'again', 'say', 'pace', 'gone', 'point', 'tapped', 'not_measured', 'verdict_line', 'prompt_rows', 'prompt_row', 'turn_end_word', 'turn_ended'].map((n) => fn(lib, n)).join('\n')
      + '\n' + ['tool_type', 'road_words', 'pane_fit', 'seen', 'tool_cell'].map((n) => fn(ends, n)).join('\n');
    const pre = `set -euo pipefail
cfg=${dir}; helper=${helper}; tap=${tap}; cells=${le}/cells; : > "$cells"; n=0; pace_secs=3; first_secs=3; turn_secs=3; enter_secs=3
unset SECONDS; SECONDS=0; sleep() { SECONDS=$((SECONDS + 1)); }
tmm() { ${cli.during ? `[ -e ${join(dir, 'during.done')} ] || { : > ${join(dir, 'during.done')}; node ${join(dir, 'during.js')}; };` : ''} echo "lecodex2 [codex] ${cli.room ?? 'idle'}"; }; codex() { echo "codex-cli 0.166.0"; }
tmux() { local m; m=$(head -n1 ${join(dir, 'modes')}); [ "$(wc -l < ${join(dir, 'modes')})" -gt 1 ] && sed -i 1d ${join(dir, 'modes')}; echo "lecodex2 $m"; }
${shell.replaceAll('/work/le/', `${le}/`)}
tool_cell codex lecodex2 %7 1500 ${road}
echo "file $(tr '\\n' '|' < "$cells")"`;
    const r = await run('bash', ['-c', pre]);
    await g.close();
    return { lines: r.out.trim().split('\n'), asked: g.asked.map((a) => (a.method === 'send_keys' && !a.params.literal ? `key ${a.params.keys}` : a.method)), err: r.err };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
};
const tail = 'prompts of another line 0; prompts without a word of the check 0';
const agrees = (n: number) => `the bounded cross-check agrees: texts ${n}, the CLI's own by count 0`;
const line = (road: string, word: string, n: number, after = 'idle at the pace yes') => `live-check: long-echo: codex 1500 ${road}: body 1500 characters: ${word}; ${tail}; ${agrees(n)}; ${after}`;
const turn = (end: string, room = 'idle') => `its turn after the prompt: ${end}; the room said ${room}`;
const paste = 'terminal paste + tool Enter';

// (2) ONE TOOL-TYPED CELL: the road's words, the one judge's word with no stamp, 'idle at the pace'; the wait for a
// CLI that never submits ends at its deadline on a read that found nothing; a pane in a mode gets NO key; a refusal
// is the typing program's own line.
test('(2) a tool-typed cell prints the road\'s words, the one judge\'s word with no stamp and its turn\'s end read in the store; a pane in a mode gets no key (#285)', async () => {
  {
    const { lines, asked, err } = await drive({ echoAt: 1, end: 'completed' }, 'paste');
    assert.deepEqual(lines, [line(paste, 'whole', 1, turn('completed')), `file cell codex whole; ${tail}; ${agrees(1)}; its turn after the prompt: completed|`], err);
    assert.deepEqual(asked, ['paste_text', 'key Enter']);
  }
  {
    const { lines, err } = await drive({ echoAt: 1, end: 'completed' }, 'keys');
    assert.equal(lines[0], line('keys in 1 commands + tool Enter', 'whole', 1, turn('completed')), err);
  }
  {
    const { lines, err } = await drive({}, 'paste');
    assert.deepEqual(lines, [
      "live-check: long-echo: timed out after 3s: lecodex2's 1500 paste line in the tap",
      line(paste, 'the tap holds no prompt', 0), `file cell codex the tap holds no prompt; ${tail}; ${agrees(0)}|`,
    ], err);
  }
  {
    const { lines, asked, err } = await drive({ echoAt: 1, mode: ['1'] }, 'paste');
    assert.deepEqual(lines, [
      'live-check: long-echo: codex (codex-cli 0.166.0): not-measured not-bound-or-in-a-mode before its 1500 paste line',
      'file not-measured codex not-bound-or-in-a-mode before its 1500 paste line|',
    ], err);
    assert.deepEqual(asked, [], 'no key was written');
  }
  {
    const { lines, asked, err } = await drive({ refuse: true }, 'paste');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex (codex-cli 0.166.0): not-measured refused 1 of 2 in its 1500 paste line'], err);
    assert.deepEqual(asked, ['paste_text']);
  }
  {
    // Ruling 285-11 (1): the tap holds the prompt, the product has no row of it yet and the room says idle: NOT 'idle
    // at the pace yes'; at the wait's deadline, not measured by name.
    const { lines, err } = await drive({ echoAt: 1, noRow: true }, 'paste');
    assert.deepEqual(lines, [
      "live-check: long-echo: timed out after 3s: lecodex2's 1500 paste line's prompt row",
      'live-check: long-echo: codex (codex-cli 0.166.0): not-measured the product recorded no prompt of the line after its 1500 paste line',
      'file not-measured codex the product recorded no prompt of the line after its 1500 paste line|',
    ], err);
  }
  {
    // Ruling 285-11 (2): a typing program that ends with no line is not a refusal.
    const { lines, err } = await drive({ dies: true }, 'paste');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex (codex-cli 0.166.0): not-measured the typing program ended without its line (exit 1) in its 1500 paste line'], err);
  }
  // Ruling 285-11 (1) as made exact (notes 214, 217, 218): the fence is the store's order, never the room's word. The
  // room says idle in every case below; the turn's word is a printed fact (ruling 285-13 (1): no cell keeps its agent).
  const timedEnd = "live-check: long-echo: timed out after 3s: lecodex2's turn's end after its 1500 paste line";
  for (const [cli, end, , timed] of [
    [{ echoAt: 1 }, 'not ended at the final read', 1, true], // the row, the room at its stale idle, no end
    [{ echoAt: 1, end: 'failed' }, 'failed', 1, false],
    [{ echoAt: 1, end: 'interrupted' }, 'interrupted', 1, false],
    [{ echoAt: 1, end: 'completed', endFirst: true }, 'not ended at the final read', 1, true], // an end OLDER than the prompt row
    [{ echoAt: 1, end: 'completed', endWin: 'leother' }, 'not ended at the final read', 1, true], // another window's end
    [{ echoAt: 1, end: 'permission_required' }, 'not ended at the final read', 1, true], // an ask is not an end
  ] as [Cli, string, number, boolean][]) {
    const { lines, err } = await drive(cli, 'paste');
    assert.deepEqual(lines, [...(timed ? [timedEnd] : []), line(paste, 'whole', 1, turn(end)), `file cell codex whole; ${tail}; ${agrees(1)}; its turn after the prompt: ${end}|`], `${JSON.stringify(cli)} ${err}`);
  }
  // Ruling 285-12 (1): the window's NEWEST turn fact decides. A later prompt (tapped too, so one stray prompt and two
  // texts agree) after the end is a turn open again; a later end after it closes it; of two ends the newest's word.
  const more = 'prompts of another line 0; prompts without a word of the check 1';
  for (const [after, end, , timed, mine] of [
    [['completed', 'prompt'], 'not ended at the final read', 1, true, more],
    [['completed', 'prompt', 'completed'], 'completed', 0, false, more],
    [['failed', 'completed'], 'completed', 0, false, tail],
  ] as [string[], string, number, boolean, string][]) {
    const { lines, err } = await drive({ echoAt: 1, after }, 'paste');
    const n = mine === tail ? 1 : 2;
    assert.deepEqual(lines, [...(timed ? [timedEnd] : []), `live-check: long-echo: codex 1500 ${paste}: body 1500 characters: whole; ${mine}; ${agrees(n)}; ${turn(end)}`, `file cell codex whole; ${mine}; ${agrees(n)}; its turn after the prompt: ${end}|`], `${after} ${err}`);
  }
  {
    // Ruling 285-13 (1): ONE SNAPSHOT. The end is seen by the wait at once (no 'timed out' line), then a later prompt
    // arrives during the room's read: the line's witness counts it AND its turn's word is the verdict's, 'not ended at
    // the final read' (ruling 285-14: no duration, since no wait ran out), never 'completed' beside it. Its pair is the
    // row above where the reopening prompt is there before the wait: the wait's own 'timed out' line, then the same word.
    const { lines, err } = await drive({ echoAt: 1, end: 'completed', during: true }, 'paste');
    assert.deepEqual(lines, [`live-check: long-echo: codex 1500 ${paste}: body 1500 characters: whole; ${more}; ${agrees(2)}; ${turn('not ended at the final read')}`, `file cell codex whole; ${more}; ${agrees(2)}; its turn after the prompt: not ended at the final read|`], err);
  }
  // Ruling 285-12 (3): the line is evidence only in the form for the road that was ASKED, its count the program's own
  // plan, a refusal's steps the asked road's; anything else ended without its line.
  const ended = (code: number) => `live-check: long-echo: codex (codex-cli 0.166.0): not-measured the typing program ended without its line (exit ${code}) in its 1500`;
  for (const [stub, road] of [
    [{ line: 'typed paste', code: 0 }, 'keys'], [{ line: 'typed enter', code: 0 }, 'paste'], [{ line: 'refused 9 of 1', code: 1 }, 'paste'],
    [{ line: 'refused 3 of 2', code: 1 }, 'paste'], [{ line: 'typed keys 2', code: 0, plan: '1' }, 'keys'], [{ line: 'refused 1 of 2', code: 1, plan: '2' }, 'keys'],
  ] as [{ line: string; code: number; plan?: string }, string][]) {
    const { lines, err } = await drive({ echoAt: 1, stub }, road);
    assert.deepEqual(lines.slice(0, 1), [`${ended(stub.code)} ${road} line`], `${JSON.stringify(stub)} ${err}`);
  }
  {
    // A refusal in its asked road's own steps is the product's: 'refused S of T'.
    const { lines, err } = await drive({ stub: { line: 'refused 2 of 3', code: 1, plan: '2' } }, 'keys');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex (codex-cli 0.166.0): not-measured refused 2 of 3 in its 1500 keys line'], err);
  }
});
