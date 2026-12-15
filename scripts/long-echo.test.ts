import './test-preload.mjs'; // first: the host refusal before any body (board #282)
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
import { BUDGETED, LIFETIME_S, PARTS, lineFilter, liveRunArgs, partRefusal, positions, prefixOf, scriptsOf, sharedState, vocabulary } from './live-docker.mjs';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const lib = readFileSync(join(repoRoot, 'docker/live/long-echo-lib.sh'), 'utf8');
// Board #291: the one idle, moved out of the lib into its own file, which live-check.sh sources before any check.
const idleSh = readFileSync(join(repoRoot, 'docker/live/agent-idle.sh'), 'utf8');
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
/** What the stand-in does with a request: true ok; false an error; 'close' takes it and closes with no reply;
 * 'silent' takes it and never replies; 'ack-close' replies ok and then closes; 'empty' replies with its id and an empty
 * result (neither success nor error); 'null' replies with a JSON null. */
type Door = boolean | 'close' | 'silent' | 'ack-close' | 'empty' | 'null';
/** A stand-in for the gateway's WebSocket door (RFC 6455, text frames only, as much as the tool's client uses): it
 * greets, takes the auth (on its `dropAuth`th connection it closes instead), and answers each request by `answer`,
 * recording each. */
const gateway = (answer: (a: Asked, n: number) => Door, onAsked: (a: Asked) => void = () => {}, dropAuth = 0) => new Promise<{ port: number; asked: Asked[]; close: () => Promise<void> }>((resolve) => {
  const asked: Asked[] = [];
  const socks = new Set<Socket>();
  let conns = 0;
  const send = (s: Socket, obj: unknown) => {
    const data = Buffer.from(JSON.stringify(obj));
    const head = data.length < 126 ? Buffer.from([0x81, data.length]) : data.length < 65536 ? Buffer.from([0x81, 126, data.length >> 8, data.length & 255]) : (() => { const h = Buffer.alloc(10); h[0] = 0x81; h[1] = 127; h.writeBigUInt64BE(BigInt(data.length), 2); return h; })();
    s.write(Buffer.concat([head, data]));
  };
  const server: Server = createServer((s) => {
    socks.add(s);
    conns += 1;
    const conn = conns;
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
        if (m.method === 'auth') { if (conn === dropAuth) { s.destroy(); return; } send(s, { id: m.id, result: { authenticated: m.params?.token === 'le285-inert-token' } }); continue; }
        const a = { method: m.method, params: m.params };
        asked.push(a);
        onAsked(a);
        const how = answer(a, asked.length);
        if (how === 'close') { s.destroy(); return; }
        if (how === 'silent') continue;
        if (how === 'empty') { send(s, { id: m.id, result: {} }); continue; }
        if (how === 'null') { send(s, null); continue; }
        send(s, how ? { id: m.id, result: { ok: true } } : { id: m.id, error: { code: -1, message: 'refused by the stand-in' } });
        if (how === 'ack-close') { s.end(); s.destroy(); return; }
      }
    });
  });
  server.listen(0, '127.0.0.1', () => resolve({
    port: (server.address() as { port: number }).port,
    asked,
    close: () => new Promise<void>((r) => { for (const s of socks) s.destroy(); server.close(() => r()); }),
  }));
});
/** Every line the tool printed in these rows (stdout and stderr), for the preflight through the runner's filter. */
const PRINTED = new Set<string>();
/** A child run WITHOUT blocking this process (the stand-in gateway answers meanwhile): its stdout and exit code. */
const run = (cmd: string, args: string[], env: Record<string, string> = {}) => new Promise<{ out: string; err: string; code: number | null }>((resolve) => {
  // The check's name, as live-check.sh sets it: the lib's ok and bad print it (#285 step B (5)).
  const c = spawn(cmd, args, { env: { ...process.env, check: 'long-echo', ...env } });
  let out = ''; let err = '';
  c.stdout.on('data', (d) => { out += d; });
  c.stderr.on('data', (d) => { err += d; });
  c.on('close', (code) => { for (const l of `${out}\n${err}`.split('\n')) if (/^live-check: long-echo(-ends|-roads)?: /u.test(l)) PRINTED.add(l.replace(/^live-check: long-echo(-ends|-roads)?: /u, 'live-check: long-echo: ')); resolve({ out, err, code }); });
});
const config = (dir: string, port: number) => writeFileSync(join(dir, 'config.toml'), `host = "127.0.0.1"\nport = ${port}\ntoken = "le285-inert-token"\n`);

// (2) THE TOOL-TYPED MODE's typing program (ruling 285-6 (5)): one connection, the product's own RPCs only, one closed
// answer line. The stand-in gateway records what it was asked: the paste road is paste_text with exactly the file's
// bytes, then send_keys Enter (the named key, no literal flag); the keys road is send_keys with the literal flag in
// stretches of at most 16,000 bytes, never cutting a character, that join to exactly the file's bytes, then the Enter.
// A refused step ends the road there (nothing after it is asked), and the line names the step, never the product's
// text; a door it cannot reach, a config it cannot read or a target that is not a pane id: 'unreachable before any
// request'.
test('(2) the tool types through the product\'s paste_text and send_keys RPCs only, and says one closed line (#285)', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-type-'));
  try {
    const type = heredoc(ends, 'type.mjs', dir);
    const file = join(dir, 'line.tool');
    const enter = { method: 'send_keys', params: { target: '%7', keys: 'Enter' } };
    const before = 'unreachable before any request';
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
      assert.equal(await answer('typed keys 2'), '6 3 the typing program ended without its line (exit 0)');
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
      assert.deepEqual([bad.out, bad.code], [`${before}\n`, 2], 'a target that is not a pane id types nothing');
      assert.equal(g.asked.length, 1);
      // The door gone (the stand-in closed): nothing was written.
      const gone = await run(process.execPath, [type, 'enter', dir, '%7']);
      assert.deepEqual([gone.out, gone.code], [`${before}\n`, 2]);
      rmSync(join(dir, 'config.toml'));
      const none = await run(process.execPath, [type, 'enter', dir, '%7']);
      assert.deepEqual([none.out, none.code], [`${before}\n`, 2], 'no config');
    }
    // Ruling 285-15 (3) with its two precisions: WHERE THE PROGRAM STOPPED, from the steps whose replies it read and
    // whether a request is outstanding. Each lane says what the stand-in was asked. The mutant each lane fails on: the
    // one word 'unreachable' for all of them.
    // A port the WebSocket cannot open (validator's plant: the constructor throws): nothing was written, by name.
    {
      writeFileSync(join(dir, 'config.toml'), 'host = "127.0.0.1"\nport = 99999\ntoken = "le285-inert-token"\n');
      const r = await run(process.execPath, [type, 'enter', dir, '%7']);
      assert.deepEqual([r.out, r.code], [`${before}\n`, 2], r.err);
    }
    writeFileSync(file, 'LE279-codex-1500-paste-t03 t03n00001');
    for (const [door, dropAuth, env, want, code, asked] of [
      [() => true, 1, [], before, 2, []], // the door closes on the auth: no request was written
      [() => 'close', 0, [], 'no reply to step 1 of 2', 3, ['paste_text']], // the paste taken, the door closed with no reply
      [() => 'silent', 0, ['0.5'], 'no reply to step 1 of 2', 3, ['paste_text']], // taken, never answered: the program's own limit, its argument
      [(_: Asked, n: number) => (n === 1 ? 'ack-close' : true), 0, [], 'stopped after 1 of 2 steps, none outstanding', 4, ['paste_text']], // closed after the paste's reply, before the Enter
      [(_: Asked, n: number) => (n === 2 ? 'close' : true), 0, [], 'no reply to step 2 of 2', 3, ['paste_text', 'send_keys']], // the Enter taken, no reply
      // An answer that is neither the product's success nor its error envelope is no reply READ, never a refusal
      // (validator's HOLD at 612ce92f). Mutant: any answer without ok taken for 'refused'.
      [() => 'empty', 0, [], 'no recognised reply to step 1 of 2', 5, ['paste_text']],
      [() => 'null', 0, [], 'no recognised reply to step 1 of 2', 5, ['paste_text']],
      [() => false, 0, [], 'refused 1 of 2', 1, ['paste_text']], // the error envelope: the refusal
    ] as [(a: Asked, n: number) => Door, number, string[], string, number, string[]][]) {
      const g = await gateway(door, () => {}, dropAuth);
      config(dir, g.port);
      const r = await run(process.execPath, [type, 'paste', dir, '%7', file, ...env]);
      await g.close();
      assert.deepEqual([r.out, r.code, g.asked.map((a) => a.method)], [`${want}\n`, code, asked], r.err);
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
 * that answers this line and exit, its plan `plan`; `door`: what the stand-in does with the request of that number;
 * `room`: the bound agent's state in the room's structured list at each read in turn, 'fail' a read that fails,
 * 'absent' a list without it, 'inconclusive' / 'sessionabsent' / 'nopanes' an answer whose 'panes' is 'failed' / 'absent'
 * / missing, listing it idle, the last one kept; `others`: other agents in that list, by name, with their states; `plant`: the line the
 * CLI submits with no key, at that step of the row's clock (`at`) or during that read of the room (`room`), `frag` its
 * tag-only words, `other` a person's prompt of no cell, `junk` a payload the tool cannot read, `noRow` the tap only; `dropAuth`: the stand-in closes on that
 * connection's auth; `ghost`: with the submit, the product also stores a prompt row the tap does not hold). */
type Plant = { at?: number; room?: number; frag?: boolean; junk?: boolean; noRow?: boolean; other?: boolean; otherSession?: boolean };
type Cli = { foreign?: string[]; otherSession?: boolean; others?: Record<string, string>; dropAuth?: number; ghost?: boolean; echoAt?: number; refuse?: boolean; mode?: string[]; room?: string | string[]; noRow?: boolean; dies?: boolean; end?: string; endWin?: string; endFirst?: boolean; after?: string[]; stub?: { line: string; code: number; plan?: string }; during?: boolean; door?: Record<number, Door>; plant?: Plant; fragAt?: number };
/** ONE tool-typed cell as the driver runs it (tool_cell, and with `extra` the extra Enter after it, cut out of
 * long-echo-b.sh, over the lib's own readers, wait, pace and print lines), the real typing program against the
 * stand-in gateway. THE CLOCK IS THE ROW'S: SECONDS is an ordinary variable and the shell's sleep a function that steps
 * it by one, as the wait rows do; the windows are 3 s here. Returns the TOOL'S printed lines and what the gateway was
 * asked; with `extra`, the last line before the cells' file says whether the first attempt's record was sealed. */
const drive = async (cli: Cli, road: string, extra = false) => {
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
    db.exec("CREATE TABLE activity (id INTEGER PRIMARY KEY, session TEXT NOT NULL DEFAULT 's1', win TEXT, kind TEXT, text TEXT, via TEXT)");
    db.close();
    let typed = ''; let enters = 0;
    const submit = () => {
      // `fragAt`: the CLI submits only the line's tagged words at that Enter (no marker): a prompt of the line all the same.
      if (enters === cli.fragAt) typed = typed.slice(typed.indexOf(' t01n'));
      writeFileSync(join(tap, `${Date.now()}-${enters}.json`), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: typed }));
      if (cli.noRow) return;
      const st = new DatabaseSync(join(dir, 'state.db'));
      const c = [...typed];
      const end = () => { if (cli.end) st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run(cli.endWin ?? 'lecodex2', 'notif', cli.end, ''); };
      if (cli.endFirst) end();
      // `otherSession`: the product's row is of ANOTHER session's window of the same name (ruling 285-19 (2)).
      st.prepare('INSERT INTO activity (session, win, kind, text, via) VALUES (?, ?, ?, ?, ?)').run(cli.otherSession ? 's2' : 's1', 'lecodex2', 'prompt', c.length > 1024 ? `${c.slice(0, 1024).join('')}\u2026` : typed, 'local');
      if (cli.ghost) st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'prompt', 'a person typed this', 'local');
      if (!cli.endFirst) end();
      // `foreign`: rows of ANOTHER session's window of the same name, after the line's (an end word, or 'prompt').
      for (const x of cli.foreign ?? []) st.prepare('INSERT INTO activity (session, win, kind, text, via) VALUES (?, ?, ?, ?, ?)').run('s2', 'lecodex2', x === 'prompt' ? 'prompt' : 'notif', x === 'prompt' ? 'a prompt of another session' : x, '');
      for (const [k, x] of (cli.after ?? []).entries()) {
        if (x !== 'prompt') { st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'notif', x, ''); continue; }
        // A later prompt of the window (the CLI's own, say): its hook's payload in the tap, its row in the store.
        writeFileSync(join(tap, `later-${k}.json`), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `a later prompt ${k}` }));
        st.prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'prompt', `a later prompt ${k}`, 'local');
      }
      st.close();
    };
    const g = await gateway((_, n) => cli.door?.[n] ?? !cli.refuse, (a) => {
      if (a.method === 'paste_text') typed = a.params.text as string;
      if (a.method === 'send_keys' && a.params.literal) typed += a.params.keys as string;
      writeFileSync(join(le, 'typed'), typed);
      if (a.method === 'send_keys' && a.params.keys === 'Enter') {
        enters += 1;
        if (enters === cli.echoAt || enters === cli.fragAt) submit();
      }
    }, cli.dropAuth ?? 0);
    config(dir, g.port);
    // A later prompt of the window written DURING the room's read, after the wait on the turn's end and before the
    // final snapshot (validator's interleaving on acf7d010): its payload in the tap, its row in the store.
    if (cli.during) writeFileSync(join(dir, 'during.js'), `const fs = require('node:fs'); const { DatabaseSync } = require('node:sqlite');
fs.writeFileSync(${JSON.stringify(join(tap, 'during.json'))}, JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: 'a prompt during the read' }));
new DatabaseSync(${JSON.stringify(join(dir, 'state.db'))}).prepare('INSERT INTO activity (win, kind, text, via) VALUES (?, ?, ?, ?)').run('lecodex2', 'prompt', 'a prompt during the read', 'local');`);
    // A submit with no key (the CLI's own late arrival), by the row's plant: the typed line (or its tagged words) in
    // the tap and, unless `noRow`, the product's row of it; or a payload the tool cannot read.
    const pl = cli.plant;
    if (pl) writeFileSync(join(dir, 'plant.js'), `const fs = require('node:fs'); const { DatabaseSync } = require('node:sqlite');
const at = ${JSON.stringify(join(tap, 'plant.json'))};
if (${pl.junk === true}) { fs.writeFileSync(at, '{"prompt": '); process.exit(0); }
let t = ${pl.other === true} ? 'a person typed this' : fs.readFileSync(${JSON.stringify(join(le, 'typed'))}, 'utf8'); if (${pl.frag === true}) t = t.slice(t.indexOf(' t01n')); const c = [...t];
fs.writeFileSync(at, JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: t }));
if (!${pl.noRow === true}) new DatabaseSync(${JSON.stringify(join(dir, 'state.db'))}).prepare('INSERT INTO activity (session, win, kind, text, via) VALUES (?, ?, ?, ?, ?)').run(${JSON.stringify(pl.otherSession ? 's2' : 's1')}, 'lecodex2', 'prompt', c.length > 1024 ? c.slice(0, 1024).join('') + '\\u2026' : t, 'local');`);
    const plant = (when: string) => (pl ? `[ ${when} ] && node ${join(dir, 'plant.js')};` : '');
    const modes = cli.mode ?? ['0'];
    writeFileSync(join(dir, 'modes'), `${modes.join('\n')}\n`);
    const rooms = typeof cli.room === 'string' ? [cli.room] : cli.room ?? ['idle'];
    writeFileSync(join(dir, 'rooms'), `${rooms.join('\n')}\n`);
    const shell = ['ok', 'num', 'idle', 'await', 'again', 'say', 'pace', 'gone', 'point', 'tapped', 'not_measured', 'verdict_line', 'prompt_rows', 'prompt_row', 'turn_end_word', 'turn_ended'].map((n) => (n === 'idle' ? ['agent_state', 'state_is', 'idle'].map((m) => fn(idleSh, m)).join('\n') : fn(lib, n))).join('\n')
      + '\n' + ['tool_type', 'road_words', 'pane_fit', 'seen', 'tool_cell', 'look', 'others', 'sighted', 'extra_enter'].map((n) => fn(ends, n)).join('\n');
    const pre = `set -euo pipefail
cfg=${dir}; helper=${helper}; tap=${tap}; cells=${le}/cells; : > "$cells"; n=0; session=s1; pace_secs=3; first_secs=3; turn_secs=3; enter_secs=3; type_secs=${cli.door && Object.values(cli.door).includes('silent') ? '0.5' : '60'}
unset SECONDS; SECONDS=0; sleep() { SECONDS=$((SECONDS + 1)); ${plant(`$SECONDS = ${pl?.at ?? -1}`)} :; }
echo 0 > ${join(dir, 'reads')}
tmm() { ${cli.during ? `[ -e ${join(dir, 'during.done')} ] || { : > ${join(dir, 'during.done')}; node ${join(dir, 'during.js')}; };` : ''} local k m; k=$(($(cat ${join(dir, 'reads')}) + 1)); echo "$k" > ${join(dir, 'reads')}; ${plant(`$k = ${pl?.room ?? -1}`)} m=$(head -n1 ${join(dir, 'rooms')}); [ "$(wc -l < ${join(dir, 'rooms')})" -gt 1 ] && sed -i 1d ${join(dir, 'rooms')}; [ "$m" != fail ] || return 1; local me="{\\"name\\":\\"lecodex2\\",\\"state\\":\\"$m\\"}"; [ "$m" != absent ] || me='{"name":"lecodex20","state":"idle"}'; local panes="\\"panes\\":\\"ok\\","; case $m in inconclusive) panes="\\"panes\\":\\"failed\\"," ;; sessionabsent) panes="\\"panes\\":\\"absent\\"," ;; nopanes) panes="" ;; esac; case $m in inconclusive|sessionabsent|nopanes) me='{"name":"lecodex2","state":"idle"}' ;; esac; echo "{$panes\\"agents\\":[${Object.entries(cli.others ?? {}).map(([n, st]) => `{\\"name\\":\\"${n}\\",\\"state\\":\\"${st}\\"},`).join('')}$me]}"; }; tmux() { local m; m=$(head -n1 ${join(dir, 'modes')}); [ "$(wc -l < ${join(dir, 'modes')})" -gt 1 ] && sed -i 1d ${join(dir, 'modes')}; [ "$m" != fail ] || return 1; echo "lecodex2 $m"; }
${shell.replaceAll('/work/le/', `${le}/`)}
tool_cell codex lecodex2 %7 1500 ${road} one
${extra ? `snap() { find ${le} -path '*.tap/*' -type f -print0 | sort -z | xargs -0r cksum; }
cp "$cells" ${join(le, 'first')}; first=$(snap)
extra_enter codex lecodex2 %7 1500 'one ${road}' 'the first typing reply' "${le}/$marker.tool" tool
s=yes; head -c "$(wc -c < ${join(le, 'first')})" "$cells" | cmp -s - ${join(le, 'first')} || s=no; [ "$first" = "$(snap)" ] || s=no; echo "sealed $s"` : ''}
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
const line = (road: string, word: string, n: number, after = 'idle at the pace yes') => `live-check: long-echo: codex 1500 one ${road}: body 1500 characters: ${word}; ${tail}; ${agrees(n)}; ${after}`;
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
      "live-check: long-echo: timed out after 3 s: lecodex2's 1500 one paste line in the tap",
      line(paste, 'the tap holds no prompt', 0), `file cell codex the tap holds no prompt; ${tail}; ${agrees(0)}|`,
    ], err);
  }
  {
    const { lines, asked, err } = await drive({ echoAt: 1, mode: ['1'] }, 'paste');
    assert.deepEqual(lines, [
      'live-check: long-echo: codex: not-measured not-bound-or-in-a-mode before its 1500 one paste line',
      'file not-measured codex not-bound-or-in-a-mode before its 1500 one paste line|',
    ], err);
    assert.deepEqual(asked, [], 'no key was written');
  }
  {
    const { lines, asked, err } = await drive({ refuse: true }, 'paste');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex: not-measured refused 1 of 2 in its 1500 one paste line'], err);
    assert.deepEqual(asked, ['paste_text']);
  }
  {
    // Ruling 285-11 (1): the tap holds the prompt, the product has no row of it yet and the room says idle: NOT 'idle
    // at the pace yes'; at the wait's deadline, not measured by name.
    const { lines, err } = await drive({ echoAt: 1, noRow: true }, 'paste');
    assert.deepEqual(lines, [
      "live-check: long-echo: timed out after 3 s: lecodex2's 1500 one paste line's prompt row",
      'live-check: long-echo: codex: not-measured the product recorded no prompt of the line after its 1500 one paste line',
      'file not-measured codex the product recorded no prompt of the line after its 1500 one paste line|',
    ], err);
  }
  {
    // Ruling 285-19 (2), note 389: the product's prompt row of the line in ANOTHER session's window of the same name is
    // not this cell's: not measured by the same name as no row at all. Mutant: a reader by the window name alone.
    const { lines, err } = await drive({ echoAt: 1, otherSession: true }, 'paste');
    assert.deepEqual(lines, [
      "live-check: long-echo: timed out after 3 s: lecodex2's 1500 one paste line's prompt row",
      'live-check: long-echo: codex: not-measured the product recorded no prompt of the line after its 1500 one paste line',
      'file not-measured codex the product recorded no prompt of the line after its 1500 one paste line|',
    ], err);
  }
  {
    // Ruling 285-11 (2): a typing program that ends with no line is not a refusal.
    const { lines, err } = await drive({ dies: true }, 'paste');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex: not-measured the typing program ended without its line (exit 1) in its 1500 one paste line'], err);
  }
  // Ruling 285-11 (1) as made exact (notes 214, 217, 218): the fence is the store's order, never the room's word. The
  // room says idle in every case below; the turn's word is a printed fact (ruling 285-13 (1): no cell keeps its agent).
  const timedEnd = "live-check: long-echo: timed out after 3 s: lecodex2's turn's end after its 1500 one paste line";
  for (const [cli, end, , timed] of [
    [{ echoAt: 1 }, 'not ended at the final read', 1, true], // the row, the room at its stale idle, no end
    [{ echoAt: 1, end: 'failed' }, 'failed', 1, false],
    [{ echoAt: 1, end: 'interrupted' }, 'interrupted', 1, false],
    [{ echoAt: 1, end: 'completed', endFirst: true }, 'not ended at the final read', 1, true], // an end OLDER than the prompt row
    [{ echoAt: 1, end: 'completed', endWin: 'leother' }, 'not ended at the final read', 1, true], // another window's end
    [{ echoAt: 1, end: 'permission_required' }, 'not ended at the final read', 1, true], // an ask is not an end
    // Ruling 285-19 (2), the turn's newest fact of THIS session (validator's and the reviewer's P2 at d1bbef4a): another
    // session's end in the same-named window ends nothing here; its later prompt reopens nothing here.
    [{ echoAt: 1, foreign: ['completed'] }, 'not ended at the final read', 1, true],
    [{ echoAt: 1, end: 'completed', foreign: ['prompt'] }, 'completed', 1, false],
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
    assert.deepEqual(lines, [...(timed ? [timedEnd] : []), `live-check: long-echo: codex 1500 one ${paste}: body 1500 characters: whole; ${mine}; ${agrees(n)}; ${turn(end)}`, `file cell codex whole; ${mine}; ${agrees(n)}; its turn after the prompt: ${end}|`], `${after} ${err}`);
  }
  {
    // Ruling 285-13 (1): ONE SNAPSHOT. The end is seen by the wait at once (no 'timed out' line), then a later prompt
    // arrives during the room's read: the line's witness counts it AND its turn's word is the verdict's, 'not ended at
    // the final read' (ruling 285-14: no duration, since no wait ran out), never 'completed' beside it. Its pair is the
    // row above where the reopening prompt is there before the wait: the wait's own 'timed out' line, then the same word.
    const { lines, err } = await drive({ echoAt: 1, end: 'completed', during: true }, 'paste');
    assert.deepEqual(lines, [`live-check: long-echo: codex 1500 one ${paste}: body 1500 characters: whole; ${more}; ${agrees(2)}; ${turn('not ended at the final read')}`, `file cell codex whole; ${more}; ${agrees(2)}; its turn after the prompt: not ended at the final read|`], err);
  }
  // Ruling 285-12 (3): the line is evidence only in the form for the road that was ASKED, its count the program's own
  // plan, a refusal's steps the asked road's; anything else ended without its line.
  const ended = (code: number) => `live-check: long-echo: codex: not-measured the typing program ended without its line (exit ${code}) in its 1500 one`;
  for (const [stub, road] of [
    [{ line: 'typed paste', code: 0 }, 'keys'], [{ line: 'typed enter', code: 0 }, 'paste'], [{ line: 'refused 9 of 1', code: 1 }, 'paste'],
    [{ line: 'refused 3 of 2', code: 1 }, 'paste'], [{ line: 'typed keys 2', code: 0, plan: '1' }, 'keys'], [{ line: 'refused 1 of 2', code: 1, plan: '2' }, 'keys'],
  ] as [{ line: string; code: number; plan?: string }, string][]) {
    const { lines, err } = await drive({ echoAt: 1, stub }, road);
    assert.deepEqual(lines.slice(0, 1), [`${ended(stub.code)} ${road} line`], `${JSON.stringify(stub)} ${err}`);
  }
  // Ruling 285-15 (3): where the typing program stopped is evidence only in its asked road's own steps; another
  // road's count, a step past its count, an R of T that is all of them, or the old one word, ended without its line.
  for (const [stub, road] of [
    [{ line: 'no reply to step 2 of 1', code: 3 }, 'paste'], [{ line: 'no reply to step 1 of 1', code: 3 }, 'paste'], [{ line: 'no reply to step 1 of 2', code: 4 }, 'paste'],
    [{ line: 'stopped after 2 of 2 steps, none outstanding', code: 4 }, 'paste'], [{ line: 'stopped after 1 of 3 steps, none outstanding', code: 4, plan: '1' }, 'keys'],
    [{ line: 'unreachable', code: 2 }, 'paste'], [{ line: 'unreachable before any request', code: 3 }, 'paste'],
  ] as [{ line: string; code: number; plan?: string }, string][]) {
    const { lines, err } = await drive({ echoAt: 1, stub }, road);
    assert.deepEqual(lines.slice(0, 1), [`${ended(stub.code)} ${road} line`], `${JSON.stringify(stub)} ${err}`);
  }
  // The same three places on the cell's roads, by the real program against the stand-in: each is the program's own
  // words, and none of them is 'refused' or 'not typed'.
  for (const [cli, road, want] of [
    [{ dropAuth: 1 }, 'paste', 'unreachable before any request'],
    [{ door: { 1: 'close' } }, 'paste', 'no reply to step 1 of 2'],
    [{ door: { 1: 'silent' } }, 'keys', 'no reply to step 1 of 2'],
    [{ door: { 1: 'ack-close' } }, 'paste', 'stopped after 1 of 2 steps, none outstanding'],
    [{ door: { 1: 'ack-close' } }, 'keys', 'stopped after 1 of 2 steps, none outstanding'],
  ] as [Cli, string, string][]) {
    const { lines, err } = await drive(cli, road);
    assert.deepEqual(lines.slice(0, 1), [`live-check: long-echo: codex: not-measured ${want} in its 1500 one ${road} line`], `${JSON.stringify(cli)} ${err}`);
  }
  {
    // A refusal in its asked road's own steps is the product's: 'refused S of T'.
    const { lines, err } = await drive({ stub: { line: 'refused 2 of 3', code: 1, plan: '2' } }, 'keys');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex: not-measured refused 2 of 3 in its 1500 one keys line'], err);
  }
});

// (3) THE EXTRA ENTER (ruling 285-6 (1) as amended, (f), (g); ruling 285-15 with notes 288 and 290), after the first
// attempt's line is printed. The row's clock: the first attempt's window ends at 3, the quiet one at 6 (Q is its LAST
// successful no-prompt poll), the second window is counted from the extra Enter's reply. Every lane asserts the TOOL'S
// own line, the keys the stand-in was asked (zero or one more Enter), and that the first attempt's record (its
// cells'-file line and its tap's copy) is byte-equal after the diagnostic ('sealed yes'). The mutant each lane fails on
// is named beside it.
// Ruling 285-36 (1): 'receipt' is the PRODUCT's word (the store's receipt of the message); the extra Enter's outcome is
// the reply to its own key, so no line of extra_enter's body says 'receipt' (a renamed outcome left in one place would
// read as the message's receipt arriving after the Enter, the opposite of what is measured).
test('(3) the extra Enter never says receipt: its outcome is its own key\'s reply (#285, ruling 285-36)', () => {
  const body = fn(ends, 'extra_enter');
  assert.ok(body.length > 0 && body.includes('extra Enter typed, its reply read') && body.includes('enter $b $tag typed'), 'its outcome line and its cells\' file word');
  assert.doesNotMatch(body, /receipt/u);
});

test('(3) the extra Enter: eligibility said positively, the three reads right before one key, three outcomes after its RPC, the sight judged after the product\'s row; the first attempt sealed (#285)', async () => {
  const first = "live-check: long-echo: timed out after 3 s: lecodex2's 1500 one paste line in the tap";
  const quiet = "live-check: long-echo: timed out after 3 s: lecodex2's 1500 one paste line, no key";
  const second = "live-check: long-echo: timed out after 3 s: lecodex2's 1500 one paste line after the extra Enter";
  const none = line(paste, 'the tap holds no prompt', 0);
  const head = 'live-check: long-echo: codex 1500 one paste: ';
  const q = 'no prompt of the line in the tap 6 s since the first typing reply';
  const one = (cli: Cli) => drive(cli, 'paste', true);
  {
    // The CLI submits only at the extra Enter: the receipt, Q, the read that saw it, the judge's word after the row.
    const { lines, asked, err } = await one({ echoAt: 2 });
    assert.deepEqual(lines, [first, none, quiet, `${head}extra Enter typed, its reply read; ${q}; first seen 0 s since the extra Enter reply: whole`, 'sealed yes', `file cell codex the tap holds no prompt; ${tail}; ${agrees(0)}|enter codex 01 typed|`], err);
    assert.deepEqual(asked, ['paste_text', 'key Enter', 'key Enter'], 'one extra Enter, nothing else');
  }
  // [the CLI, the diagnostic's line, the requests the stand-in saw, the cells'-file word, the lines before it]
  const extra = ['paste_text', 'key Enter', 'key Enter'];
  const no = ['paste_text', 'key Enter'];
  for (const [cli, said, ask, word, before] of [
    // Not arrived: said only because the second window's wait ran to its deadline. Mutant: the word on any non-sight.
    [{}, `extra Enter typed, its reply read; ${q}; no prompt of the line arrived within T`, extra, 'typed', [first, none, quiet, second]],
    // ANOTHER prompt in the quiet window (a person's): no prompt OF THE LINE, said so, and the key (validator's HOLD at
    // 612ce92f). Mutant: 'nothing in the tap'.
    [{ plant: { at: 5, other: true } }, `extra Enter typed, its reply read; ${q}; other prompts in the tap 1; no prompt of the line arrived within T; other prompts in the tap 1`, extra, 'typed', [first, none, quiet, second]],
    // The Enter's answer is an empty result: attempted, its outcome not measured, never a refusal.
    [{ door: { 3: 'empty' } }, `extra Enter attempted; its outcome not measured: no recognised reply to step 1 of 1; ${q}`, extra, 'unmeasured', [first, none, quiet]],
    // The product's REFUSAL of the Enter (its error envelope): one request counted, its outcome not measured.
    [{ door: { 3: false } }, `extra Enter attempted; its outcome not measured: refused 1 of 1; ${q}`, extra, 'unmeasured', [first, none, quiet]],
    // A sight after the Enter with no product row: said by name, no judge's word. Mutant: the verdict asked at once.
    [{ echoAt: 2, noRow: true }, `extra Enter typed, its reply read; ${q}; first seen 0 s since the extra Enter reply: the product recorded no prompt of the line`, extra, 'typed',
      [first, none, quiet, "live-check: long-echo: timed out after 3 s: lecodex2's prompt row of the line after the sight in the enter window"]],
    // The verdict's not-measured words pass through as what they are. Mutant: one word ('the tap could not be read') for all.
    [{ echoAt: 2, ghost: true }, `extra Enter typed, its reply read; ${q}; first seen 0 s since the extra Enter reply: not judged: witness: a prompt row the tap does not hold, of 2 rows and 1 tapped prompts`, extra, 'typed', [first, none, quiet]],
    // A reply lost AFTER the call (the Enter taken, the door closed): attempted, never 'no extra Enter'. Mutant: 'no extra Enter: <its line>'.
    [{ echoAt: 2, door: { 3: 'close' } }, `extra Enter attempted; its outcome not measured: no reply to step 1 of 1; ${q}`, extra, 'unmeasured', [first, none, quiet]],
    // The door closed before any request of the Enter's program: no key can have been pressed.
    [{ dropAuth: 2 }, `no extra Enter: the door was not reached; ${q}`, no, 'none', [first, none, quiet]],
    // A sight in the quiet window: the read's time, the judge's word after the product's row, and no key.
    [{ plant: { at: 5 } }, 'no extra Enter: a prompt of the line first seen 5 s since the first typing reply, with no key: whole', no, 'late', [first, none]],
    // A sight whose product row is of ANOTHER session's window of the same name (ruling 285-19 (2)): no row of this line.
    [{ plant: { at: 5, otherSession: true } }, 'no extra Enter: a prompt of the line first seen 5 s since the first typing reply, with no key: the product recorded no prompt of the line', no, 'late', [first, none]],
    // A TAGGED FRAGMENT in the quiet window is a prompt of the line (ruling 285-15 (1)). Mutant: the marker-only count.
    [{ plant: { at: 5, frag: true } }, 'no extra Enter: a prompt of the line first seen 5 s since the first typing reply, with no key: other suffix', no, 'late', [first, none]],
    // A payload the tool cannot read in the quiet window is not 'no prompt'. Mutant: the count mode's 0 for it.
    [{ plant: { at: 5, junk: true } }, 'no extra Enter: the tap could not be read in the quiet window; tap reads asked again 1', no, 'none', [first, none, `${quiet}; tap reads asked again 1`]],
    // The three reads right before the key, in order. The room busy at its fresh read (the pace said idle).
    [{ room: ['idle', 'running'] }, `no extra Enter: the agent was not idle before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    [{ room: ['idle', 'fail'] }, `no extra Enter: the agent's idle could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    // The room's answer is read for the EXACT bound agent (ruling 285-16 (3)): another agent whose name ends with it, or
    // begins with it, idle while the bound one runs, never authorises the key. Mutant: the pattern over the printed list.
    [{ room: ['idle', 'running'], others: { 'alias-lecodex2': 'idle' } }, `no extra Enter: the agent was not idle before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    [{ room: ['idle', 'running'], others: { lecodex22: 'idle' } }, `no extra Enter: the agent was not idle before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    // The bound agent absent from the list, or a state that is no word of the product's four: could not be read.
    [{ room: ['idle', 'absent'] }, `no extra Enter: the agent's idle could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    [{ room: ['idle', 'asleep'] }, `no extra Enter: the agent's idle could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    // The product says its own observation is not conclusive (panes 'failed'), its rows listing the bound agent idle:
    // no reading, no key (validator's HOLD at 81ba499b). Mutant: the agents list trusted whatever 'panes' says.
    [{ room: ['idle', 'inconclusive'] }, `no extra Enter: the agent's idle could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    // The product's own states (ruling 285-18 (1)): an exited agent is read and not idle; a fresh one 'starting' at the
    // pace is read and not idle, so its pace waits with NO asked-again count, then reads idle. Mutant: the four words.
    [{ room: ['idle', 'exited'] }, `no extra Enter: the agent was not idle before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    [{ room: ['starting', 'idle', 'running'] }, `no extra Enter: the agent was not idle before the Enter; ${q.replace('6 s', '7 s')}`, no, 'none', [first, none, quiet]],
    // The rows are trusted only when the product's answer says 'panes' is exactly 'ok' (ruling 285-18 (2)): the session
    // absent, or no 'panes' at all, beside an idle row of the bound agent: could not be read, no key.
    [{ room: ['idle', 'sessionabsent'] }, `no extra Enter: the agent's idle could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    [{ room: ['idle', 'nopanes'] }, `no extra Enter: the agent's idle could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    // The pane unreadable at its fresh read, and the tap unreadable at the LAST read (a payload planted during the room's read).
    [{ mode: ['0', '0', 'fail'] }, `no extra Enter: the pane could not be read after the quiet window; ${q}`, no, 'none', [first, none, quiet]],
    [{ plant: { room: 2, junk: true } }, `no extra Enter: the tap could not be read before the Enter; ${q}`, no, 'none', [first, none, quiet]],
    [{ mode: ['0', '0', '1'] }, `no extra Enter: the pane is not the agent's or is in a mode after the quiet window; ${q}`, no, 'none', [first, none, quiet]],
    // A prompt planted during the final idle read is seen by the LAST tap read. Mutant: the tap not read after the room.
    [{ plant: { room: 2 } }, 'no extra Enter: a prompt of the line first seen 6 s since the first typing reply, with no key: whole', no, 'late', [first, none, quiet]],
    // Not eligible, each by name, no key.
    [{ echoAt: 1 }, 'no extra Enter: the tap holds a prompt of the line', no, 'none', [line(paste, 'whole', 1, turn('not ended at the final read'))]],
    [{ fragAt: 1 }, 'no extra Enter: the tap holds a prompt of the line', no, 'none', []],
    [{ refuse: true }, 'no extra Enter: the first attempt was not measured: refused 1 of 2 in its 1500 one paste line', ['paste_text'], 'none', []],
    [{ plant: { at: 1, junk: true } }, 'no extra Enter: the first attempt was not measured: the tap could not be read after its 1500 one paste line', no, 'none', []],
    [{ room: 'running' }, 'no extra Enter: the agent was not idle at the pace', no, 'none', []],
    [{ mode: ['0', '1'] }, "no extra Enter: the pane is not the agent's or is in a mode", no, 'none', [first, none]],
  ] as [Cli, string, string[], string, string[]][]) {
    const { lines, asked, err } = await one(cli);
    const at = lines.length - 3;
    assert.equal(lines[at], `${head}${said}`, `${JSON.stringify(cli)} ${err}`);
    for (const l of before) assert.ok(lines.slice(0, at).includes(l), `${JSON.stringify(cli)}: ${l} in ${lines.join('\n')}`);
    assert.equal(lines[at + 1], 'sealed yes', JSON.stringify(cli));
    assert.ok(lines[at + 2].endsWith(`|enter codex 01 ${word}|`), lines[at + 2]);
    assert.deepEqual(asked, ask, `the keys for ${JSON.stringify(cli)}`);
  }
  // Said once per run: T, the poll and the edges the figures are read at.
  const terms = await run('bash', ['-c', `${fn(lib, 'ok')}\n${fn(lib, 'again')}\n${fn(lib, 'say')}\nagain_store=0; again_room=0; enter_secs=60\n${fn(ends, 'enter_terms')}\nenter_terms`]);
  assert.equal(terms.out, "live-check: long-echo: the extra Enter's window T is 60 s (a guess: no run has printed a late arrival's delay yet); 0.5 s between polls of the tap; each figure is the shell's clock at a read, counted from the reply of an RPC it saw (the first typing reply, the extra Enter reply), never from a key or an arrival\n", terms.err);
});

// Ruling 285-18 (1): the lib's idle knows EXACTLY the product's states, read from the product's own text (the two
// constants of projects/exited.rs and the words telemetry's derive gives an AgentStatus), so the copy cannot drift.
test('(3) the room\'s idle reads exactly the product\'s five agent states (#285)', () => {
  const exited = readFileSync(join(repoRoot, 'src-tauri/src/projects/exited.rs'), 'utf8');
  const telemetry = readFileSync(join(repoRoot, 'src-tauri/src/projects/telemetry.rs'), 'utf8');
  const constants = ['STATE', 'STARTING'].map((n) => new RegExp(`^pub const ${n}: &str = "([a-z]+)";$`, 'mu').exec(exited)?.[1]);
  const derived = new Set([...telemetry.matchAll(/AgentStatus \{ state: "([a-z]+)"\.into\(\)/gu)].map((m) => m[1]));
  const product = new Set([...constants, ...derived]);
  assert.deepEqual([...product].sort(), ['exited', 'idle', 'running', 'starting', 'waiting']);
  // Board #291 (ruling 291-1 (2)): the parser is agent_state, and idle is its word compared with idle.
  const known = /\[((?:"[a-z]+"(?:, )?)+)\]\.includes\(m\[0\]\.state\)/u.exec(fn(idleSh, 'agent_state'))?.[1];
  assert.ok(known, 'agent_state names its states in one list');
  assert.deepEqual(known.split(', ').map((w) => w.slice(1, -1)).sort(), [...product].sort());
  assert.equal(fn(idleSh, 'idle'), '  idle() { state_is "$1" idle; }', 'idle is the one word that answers 0');
  assert.ok(fn(idleSh, 'agent_state').includes('process.stdout.write(m[0].state)'), 'agent_state prints the word it read');
  // The answer's own word on whether it is a reading (hub_rpc.rs roster_with: ok | absent | failed): only 'ok' is trusted.
  const hub = readFileSync(join(repoRoot, 'src-tauri/src/server/hub_rpc.rs'), 'utf8');
  const at = hub.indexOf('let panes_read = match &listed {');
  assert.ok(at >= 0, 'the roster names its panes word');
  const panes = hub.slice(at, hub.indexOf('\n    };', at));
  assert.deepEqual([...new Set([...panes.matchAll(/"(ok|absent|failed)"/gu)].map((m) => m[1]))].sort(), ['absent', 'failed', 'ok'], panes);
  assert.ok(fn(idleSh, 'agent_state').includes('j.panes !== "ok") process.exit(2)'), 'the rows are trusted only on panes ok');
});

// Ruling 285-17 (6) as confirmed (notes 344, 346): THE SETTLEMENT WORD is a total table over the four facts of one
// message: a pending row x the receipt x an unconfirmed report x the undelivered report (none | the size sentence |
// another reason). The rows are GENERATED from the product of the dimensions, their count asserted, and each tuple's
// word is its literal from the confirmed table (no tuple falls to a default). 'NM' marks a not-measured word.
test('(4) the settlement word: the 24 tuples of the four store facts, each its confirmed word or conflicts (#285)', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-table-'));
  try {
    const mod = await import(heredoc(lib, 'long-echo.mjs', dir));
    const door = 'door refused: its command is 16400 bytes; the limit 16364';
    const pr = 'a pending row beside a receipt'; const pu = 'a pending row beside an undelivered report'; const ru = 'a receipt and an undelivered report';
    // The fourth conflict is named wherever it holds (leader's answer, note 382): rows 5, 11, 17 and 23.
    const uz = 'an unconfirmed report beside a size refusal';
    const table: Record<string, string | string[]> = {
      'n n n none': 'NM no pending row, no receipt, no report', 'n n n size': door, 'n n n other': 'reported undelivered: another reason',
      'n n y none': 'reported unconfirmed; no pending row', 'n n y size': [uz], 'n n y other': 'reported unconfirmed and undelivered: another reason (no order inferred)',
      'n y n none': 'receipt read', 'n y n size': [ru], 'n y n other': [ru],
      'n y y none': 'receipt read; reported unconfirmed beside it (a late echo)', 'n y y size': [ru, uz], 'n y y other': [ru],
      'y n n none': 'NM a pending row and no outcome', 'y n n size': [pu], 'y n n other': [pu],
      'y n y none': 'reported unconfirmed, its row still pending', 'y n y size': [pu, uz], 'y n y other': [pu],
      'y y n none': [pr], 'y y n size': [pr, pu, ru], 'y y n other': [pr, pu, ru],
      'y y y none': [pr], 'y y y size': [pr, pu, ru, uz], 'y y y other': [pr, pu, ru],
    };
    let rows = 0;
    for (const p of [false, true]) for (const r of [false, true]) for (const u of [false, true]) for (const d of ['none', 'size', 'other']) {
      const key = `${p ? 'y' : 'n'} ${r ? 'y' : 'n'} ${u ? 'y' : 'n'} ${d}`;
      const s = mod.settlement({ pending: p, receipt: r, unconfirmed: u, undelivered: d === 'size' ? { kind: d, n: '16400', l: '16364' } : { kind: d } });
      const want = table[key];
      assert.ok(want !== undefined, `the table holds ${key}`);
      if (Array.isArray(want)) assert.deepEqual([s.conflicts, s.word, s.measured], [want, null, false], key);
      else assert.deepEqual([s.conflicts, s.word, s.measured], [[], want.replace(/^NM /u, ''), !want.startsWith('NM ')], key);
      rows += 1;
    }
    assert.equal(rows, 2 * 2 * 2 * 3);
    assert.equal(Object.keys(table).length, rows, 'every tuple has its word');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

// Ruling 285-17 (4), (9), note 338: the facts are of ONE message and fail closed. Over a store shaped as the product's
// (the columns the facts read), the comparator's outcome mode, as the wait asks it: the receipt already present at the
// first read with no pending row ever seen is an outcome; malformed refs are unread, never 'no receipt'; another
// message whose id holds this one's as a prefix or a suffix is not this one's; the same message in another window is
// not this window's; an unconfirmed warn is tied by its refs, a refusal by the cell's marker as a whole token.
test('(4) the store facts read one message exactly: refs by the product\'s contract, ids equal, window and marker scoped (#285)', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-facts-'));
  try {
    const file = heredoc(lib, 'long-echo.mjs', dir);
    const { DatabaseSync } = await import('node:sqlite');
    let made = 0;
    const make = (rows: [string, string, string, string][], pending: [string, string][] = []) => {
      made += 1;
      const db = join(dir, `${made}.db`);
      const d = new DatabaseSync(db);
      d.exec("CREATE TABLE activity (id INTEGER PRIMARY KEY, session TEXT, win TEXT, kind TEXT, text TEXT, via TEXT NOT NULL DEFAULT '', deliveries TEXT NOT NULL DEFAULT ''); CREATE TABLE deliveries (id INTEGER PRIMARY KEY, session TEXT, win TEXT, msg_id TEXT)");
      for (const [win, kind, text, refs] of rows) d.prepare('INSERT INTO activity (session, win, kind, text, deliveries) VALUES (?, ?, ?, ?, ?)').run('s1', win, kind, text, refs);
      for (const [win, msg] of pending) d.prepare('INSERT INTO deliveries (session, win, msg_id) VALUES (?, ?, ?)').run('s1', win, msg);
      d.close();
      return db;
    };
    const ask = async (db: string, msg = 'm-7', marker = 'LE279-codex-16384-one-t03') => (await run(process.execPath, [file, 'outcome', db, 's1', 'lecodex', '0', msg, marker])).out.trim();
    const ref = (msg: string) => JSON.stringify([{ id: 1, msg }]);
    const line = 'LE279-codex-16384-one-t03 reply with the single word ok';
    assert.equal(await ask(make([['lecodex', 'prompt', line, ref('m-7')]])), 'receipt', 'a receipt with no pending row ever seen is an outcome');
    assert.equal(await ask(make([], [['lecodex', 'm-7']])), 'pending');
    assert.equal(await ask(make([])), 'none');
    for (const bad of ['[{"id":1,"msg":7}]', ' ', '{"id":1}', '[{"msg":"m-7"}]', 'not json', '[{"id":1.5,"msg":"m-7"}]']) {
      assert.equal(await ask(make([['lecodex', 'prompt', line, bad]])), 'unread', `malformed refs ${bad}: unread, never 'no receipt'`);
    }
    assert.equal(await ask(make([['lecodex', 'prompt', line, ref('m-70')], ['lecodex', 'prompt', line, ref('xm-7')]])), 'none', 'ids that hold this one as a prefix or a suffix are not it');
    assert.equal(await ask(make([['leother', 'prompt', line, ref('m-7')]], [['leother', 'm-7']])), 'none', 'the same message in another window');
    assert.equal(await ask(make([['lecodex', 'warn', `unconfirmed: ${line}`, ref('m-7')]])), 'report', 'an unconfirmed report by its refs');
    assert.equal(await ask(make([['lecodex', 'warn', `unconfirmed: ${line}`, ref('m-8')]])), 'none', 'another message\'s unconfirmed report');
    const refusal = (m: string) => `undelivered (too long to type as one line: its command is 16400 bytes; the limit is 16364): [tmm chat 2026-12-13 04:00] human: @lecodex ${m} reply`;
    assert.equal(await ask(make([['lecodex', 'warn', refusal('LE279-codex-16384-one-t03'), '']])), 'report', 'the refusal by the cell\'s marker');
    assert.equal(await ask(make([['lecodex', 'warn', refusal('LE279-codex-16384-one-t031'), ''], ['lecodex', 'warn', refusal('LE279-codex-16384-one-t04'), '']])), 'none', 'another cell\'s marker');
    // Anchored: the sentence is matched from the row's start through its closing bracket, never searched in the text.
    assert.equal(await ask(make([['lecodex', 'warn', `unconfirmed: x ${refusal('LE279-codex-16384-one-t03')}`, '']])), 'none', 'a sentence inside another row\'s text');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

// Ruling 285-19 (3): post posts only the cell's own line: a line's file it cannot read (or an empty one) posts NOTHING
// and says so (2); an answer that is not one JSON object with a non-empty id is 1; the id is read from the answer.
test('(4) post sends only a line it read, and takes the message id from the post\'s own answer (#285)', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-post-'));
  try {
    const calls = join(dir, 'calls');
    const ask = async (file: string, answer: string, code = 0) => (await run('bash', ['-c', `${fn(lib, 'post')}
tmm() { echo "$*" >> ${calls}; printf '%s' ${JSON.stringify(answer)}; return ${code}; }
r=0; MSG=; post lecodex ${file} || r=$?; echo "$r $MSG"; wc -l < ${calls} 2>/dev/null || echo 0`])).out.trim().split('\n').map((l) => l.trim());
    const line = join(dir, 'line');
    writeFileSync(line, 'LE279-codex-1500-one-t01 reply');
    assert.deepEqual(await ask(line, '{"id":"m-1","seq":3}'), ['0 m-1', '1']);
    assert.ok(readFileSync(calls, 'utf8').includes('@lecodex LE279-codex-1500-one-t01 reply'), 'the line as read');
    rmSync(calls);
    assert.deepEqual(await ask(join(dir, 'missing'), '{"id":"m-1"}'), ['2', '0'], 'no file: nothing posted');
    writeFileSync(join(dir, 'empty'), '');
    assert.deepEqual(await ask(join(dir, 'empty'), '{"id":"m-1"}'), ['2', '0'], 'an empty file: nothing posted');
    for (const [answer, code] of [['{"id":""}', 0], ['{"seq":3}', 0], ['{"id":"m-1"} trailing', 0], ['[]', 0]] as [string, number][]) {
      rmSync(calls, { force: true });
      assert.deepEqual(await ask(line, answer, code), ['1', '1'], `${answer} exit ${code}`);
    }
    rmSync(calls, { force: true });
    assert.deepEqual(await ask(line, '{"id":"m-1"}', 1), ['3', '1'], 'the post failed: its answer is not read');
    // Each status its own words on the cell's line (ruling 285-19 (3)).
    const words = (await run('bash', ['-c', `${fn(lib, 'posted')}\nfor r in 2 3 1; do posted $r; done`])).out;
    assert.equal(words, 'the body could not be read, so nothing was posted\nthe post failed\nthe post answered no id\n');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

// Ruling 285-20 (1), note 397: EVERY statement of the lib that reads the activity table names the session, counted
// from the file, with its ONE exception by name: the point's (the table's newest id, right without a scope: an id
// above the whole table's newest is above the session's). Four scoped statements (the store's facts, promptRows,
// turnWord's newest row, the witness's rows) and the point.
test('(4) every read of the activity table is of the session, but the point (#285)', () => {
  const reads = [...lib.matchAll(/"[^"\n]*\bFROM activity\b[^"\n]*"/gu)].map((m) => m[0]);
  const point = reads.filter((q) => q.startsWith('"SELECT coalesce(max(id), 0) AS n FROM activity"'));
  const scoped = reads.filter((q) => /\bWHERE session = \? AND win = \? AND\b/u.test(q));
  assert.equal(point.length, 1, 'the point, the one exception');
  assert.equal(scoped.length, 4, reads.join('\n'));
  assert.equal(reads.length, point.length + scoped.length, `a read of the table outside the rule: ${reads.filter((q) => !point.includes(q) && !scoped.includes(q)).join('\n')}`);
});

// Rulings 285-21, 285-22: THE LEDGER AND THE TIME BUDGET, on the tool's own printed lines and its own close. The clock
// is the row's: the container's age is AGE, which the row moves (entry_age reads it afresh at every admission, as the
// run reads /proc); the lifetime is given by the road the run uses (TMM_LIVE_LIFETIME_S). The cells are stand-ins that
// write records as a cell does ('cell ...' or 'not-measured ...', and for a flagged one 'enter <backend> <tag> <word>').
const ledger = async (body: string, lifetime: string | null = '2700', age = '40', outer = 60) => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-ledger-'));
  try {
    const le = join(dir, 'le');
    mkdirSync(le);
    heredoc(lib, 'long-echo.mjs', le);
    // The parent's removal runs tmm under timeout, so the stand-in is a program: it records its call and answers TMM_RC.
    mkdirSync(join(dir, 'bin'));
    writeFileSync(join(dir, 'bin', 'tmm'), `#!/bin/sh\necho "tmm $*" >> ${join(dir, 'tmm')}\nexit "\${TMM_RC:-0}"\n`, { mode: 0o755 });
    const shell = ['ok', 'again', 'say', 'not_measured', 'verdict_line'].map((n) => fn(lib, n)).join('\n')
      + '\n' + ['entry_age', 'budget_init', 'left', 'bound_secs', 'plan_cell', 'plan_skip', 'run_cell', 'agent_name', 'close_run'].map((n) => fn(ends, n)).join('\n');
    const figures = ['first_secs', 'type_secs', 'turn_secs', 'enter_secs', 'reserve_secs', 'kill_secs', 'remove_secs', 'extra_secs', 'ready_secs', 'outcome_secs', 'control_secs'].map((v) => (new RegExp(`^  export ${v}=\\d+`, 'mu').exec(ends + lib) ?? [''])[0].trim()).join('; ');
    // check is the shell's own variable, as in live-check.sh (not exported): run_cell's child gets it by its export list.
    const script = `set -euo pipefail
unset check; check=long-echo
cells=${le}/cells; : > "$cells"; cfg=${dir}; session=s1; tap=${dir}; helper=${dir}; again_store=0; again_room=0; pace_secs=300; ${figures}
${shell.replaceAll('/work/le/', `${le}/`)}
echo $((${age} * 1000)) > ${join(dir, 'age')}; entry_age() { cat ${join(dir, 'age')}; }; age() { echo $(($(cat ${join(dir, 'age')}) + $1 * 1000)) > ${join(dir, 'age')}; }
${body}
node ${join(le, 'long-echo.mjs')} close "$cells" || echo "close exit $?"`;
    // An outer bound of the row's own, so a cell runner without its timeout turns the row RED instead of hanging it.
    const path = { PATH: `${join(dir, 'bin')}:${process.env.PATH}` };
    const r = await run('timeout', [String(outer), 'bash', '-c', script], lifetime === null ? path : { ...path, TMM_LIVE_LIFETIME_S: lifetime });
    let calls = '';
    try { calls = readFileSync(join(dir, 'tmm'), 'utf8'); } catch { /* no call */ }
    return { lines: r.out.trim().split('\n'), err: r.err, calls };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
};
// A stand-in cell: <its first record> [<its extra Enter word>]; its tag is the plan number.
const standIn = `cell() { n=$((n + 1)); local tag; tag=$(printf '%02d' "$n"); [ "$1" = whole ] && echo "cell codex whole; x" >> "$cells"; [ "$1" = prefix ] && echo "cell codex prefix 3 of 9 last word 0; x" >> "$cells"; [ "$1" = twice ] && { echo "cell codex whole; x" >> "$cells"; echo "cell codex whole; x" >> "$cells"; }; [ "$1" = lost ] && not_measured codex "the store could not be read after its 1500 one line"; [ -n "\${2:-}" ] && echo "enter codex $tag $2" >> "$cells"; return 0; }`;
const P = (s: string) => `live-check: long-echo: ${s}`;
const closeOf = (lines: string[]) => lines.find((l) => /^(PASS|FAIL): planned/u.test(l)) ?? '';

test('(4) the ledger: every line parsed whole, one bound per backend, the lines that act alone (#285)', async () => {
  {
    // A measured prefix and a flagged cell with its decision: PASS (step A's failure on a prefix is not inherited).
    const { lines, err } = await ledger(`budget_init\nplan_skip "kiro: its real CLI needs the owner's key"\nplan_cell 1 codex 8192 one paste no\nplan_cell 2 codex 8192 one paste yes\n${standIn}\nrun_cell 1 cell prefix\nrun_cell 2 cell whole none`);
    assert.deepEqual(lines.slice(1), [
      P("ledger: skipped by design: kiro: its real CLI needs the owner's key"), P('ledger: planned 1: codex 8192 one paste'), P('ledger: planned 2: codex 8192 one paste, flagged for the extra Enter'),
      'PASS: planned 2, not started by the budget 0, first-attempt records 2 (measured 2, not measured 0), skipped by design 1, extra Enter decision lines 1; the bound: per backend the first-attempt records equal the planned cells; not checked: their order, duplicate ledger claims, a flagged cell\'s decision',
    ], err);
    assert.match(lines[0], /^live-check: long-echo: the budget: lifetime 2700 s from the container's start; 40 s gone when the check began; /u);
  }
  // THE BOUND both ways, per backend (ruling 285-24 (A)); an unparseable line; an EMPTY line at validator's three places
  // (inside a frame, before it, after its end). Mutants: the bound unchecked; empty lines filtered before the forms.
  const one = 'plan_cell 1 codex 1500 one paste no';
  for (const [body, why] of [
    [`${one}\nrun_cell 1 cell twice`, 'the bound: codex has 2 first-attempt records for 1 planned cells'],
    [`${one}\nplan_cell 2 claude 1500 one paste no\nrun_cell 1 cell whole`, 'the bound: claude has 0 first-attempt records for 1 planned cells'],
    [`${one}\nrun_cell 1 cell whole\necho "cell claude whole; x" >> "$cells"`, 'the bound: claude has 1 first-attempt records for 0 planned cells'],
    [`${one}\nrun_cell 1 cell whole\necho "cell codex" >> "$cells"`, 'an invalid line "cell codex"'],
    [`${one}\nrun_cell 1 cell whole\necho "enter codex 01 none extra" >> "$cells"`, 'an invalid line "enter codex 01 none extra"'],
    [`${one}\nodd() { echo "cell codex whole; x" >> "$cells"; echo >> "$cells"; }\nrun_cell 1 odd`, 'an invalid line ""'],
    [`echo >> "$cells"\n${one}\nrun_cell 1 cell whole`, 'an invalid line ""'],
    [`${one}\nrun_cell 1 cell whole\necho >> "$cells"`, 'an invalid line ""'],
    [`plan_skip kiro\nplan_skip kiro\n${one}\nrun_cell 1 cell whole`, 'a skip declared twice'],
    // A cell that ended other than finished: its claim fails by name, whatever records stand beside it.
    [`${one}\nodd() { echo "cell codex whole; x" >> "$cells"; exit 73; }\nrun_cell 1 odd`, 'cell 1 ended with exit 73'],
    [`${one}\nodd() { echo "cell codex whole; x" >> "$cells"; exit 0; }\nrun_cell 1 odd`, 'cell 1 ended with exit 0'],
  ] as [string, string][]) {
    const { lines, err } = await ledger(`budget_init\n${standIn}\n${body}`);
    const c = closeOf(lines);
    assert.ok(c.startsWith('FAIL: ') && c.includes('; the ledger: ') && c.includes(why) && lines.at(-1) === 'close exit 1', `${why}: ${lines.join('\n')} ${err}`);
  }
  {
    // The end's two facts and no reading (ruling 285-24 (B)): its code and its limit, never what ended it.
    const { lines } = await ledger(`budget_init\n${standIn}\nplan_cell 1 codex 1500 one paste no\nodd() { echo "cell codex whole; x" >> "$cells"; exit 124; }\nrun_cell 1 odd`);
    const flg = (new RegExp('^  first_secs=(\\d+)', 'mu').exec(ends) ?? [])[1];
    assert.ok(lines.some((l) => /^live-check: long-echo: codex: cell 1 ended with 124; its limit \d+ s$/u.test(l)) && !lines.some((l) => /ran out|limit ended/u.test(l)), `${lines.join('\n')} ${flg}`);
  }
  {
    // A write into a cell's own file after its frame was closed is named by the run's close.
    const { lines } = await ledger(`budget_init\n${standIn}\nplan_cell 1 codex 1500 one paste no\nrun_cell 1 cell whole\necho "cell codex whole; x" >> "$cells.1"\nclose_run || echo "close_run exit $?"`);
    assert.ok(lines.some((l) => l.startsWith('FAIL: ') && l.includes('cell 1 wrote records after its frame was closed')) && lines.includes('close_run exit 1'), lines.join('\n'));
  }
  {
    // A not-measured cell fails the close; a name not given to the child ends it (no first record: the bound says so).
    const lost = await ledger(`budget_init\n${standIn}\nplan_cell 1 codex 1500 one paste no\nrun_cell 1 cell lost`);
    assert.ok(closeOf(lost.lines).startsWith('FAIL: planned 1, not started by the budget 0, first-attempt records 1 (measured 0, not measured 1)'), lost.lines.join('\n'));
    // The child prints through ok, which reads the check's name: it has it by run_cell's export list (#285 step B (5)).
    assert.ok(lost.lines.includes(P('codex: not-measured the store could not be read after its 1500 one line')), lost.lines.join('\n'));
    const unset = await ledger(`budget_init\nplan_cell 1 codex 1500 one paste no\nodd() { echo "$not_given" > /dev/null; echo "cell codex whole; x" >> "$cells"; }\nrun_cell 1 odd`);
    assert.ok(closeOf(unset.lines).includes('the bound: codex has 0 first-attempt records for 1 planned cells') && closeOf(unset.lines).includes('cell 1 ended with exit 1'), unset.lines.join('\n'));
  }
});

test('(4) the budget: the runner\'s lifetime read once, the container\'s one clock read at every admission, a cell started only when its enforced bound fits (#285)', async () => {
  const fig = (v: string) => Number((new RegExp(`^  export ${v}=(\\d+)`, 'mu').exec(ends + lib) ?? [])[1]);
  const after = Math.max(fig('first_secs') + fig('turn_secs'), 300);
  // #285 step B (5): every road adds the fresh agent's ready, its control line's receipt and its pace.
  const fresh = fig('ready_secs') + fig('control_secs') + 300;
  const tool = fig('type_secs') + fig('first_secs') + after + fig('extra_secs') + fresh;
  const enter = 2 * fig('enter_secs') + fig('type_secs') + fig('first_secs');
  const flagged = tool + enter;
  const product = fig('outcome_secs') + 300 + fig('extra_secs') + fresh;
  const fixed = fig('kill_secs') + fig('remove_secs') + fig('kill_secs') + fig('reserve_secs');
  {
    const { lines } = await ledger('bound_secs paste no; bound_secs keys yes; bound_secs product no; bound_secs under yes; bound_secs bisect no || echo "no bound"');
    assert.deepEqual(lines.slice(0, 5), [String(tool), String(flagged), String(product), String(product + enter), 'no bound']);
  }
  for (const life of [null, 'x', '0', String(fig('reserve_secs'))]) {
    const { lines } = await ledger(`budget_init || { echo "nothing starts"; exit 0; }\necho started`, life);
    assert.deepEqual(lines, ['live-check: long-echo: FAIL (the lifetime could not be read)', 'nothing starts'], String(life));
  }
  // EXACT equality fits; one second later the flagged cell does not, by name with what it NEEDS; the next, smaller one
  // still starts. The container was 40 s old; the row ages it T s after the first cell.
  const life = 2700; const t = life - 40 - (flagged + fixed);
  for (const [take, want] of [[t, 'PASS: planned 3, not started by the budget 0,'], [t + 1, 'FAIL: planned 3, not started by the budget 1,']] as [number, string][]) {
    const { lines, err } = await ledger(`budget_init\n${standIn}\nplan_cell 1 codex 8192 one paste no\nplan_cell 2 codex 8192 one paste yes\nplan_cell 3 codex 8192 one paste no\nrun_cell 1 cell whole\nage ${take}\nrun_cell 2 cell whole none\nrun_cell 3 cell whole`, String(life));
    assert.ok(closeOf(lines).startsWith(want), `${lines.join('\n')} ${err}`);
    if (take === t + 1) assert.ok(lines.includes(P(`codex: not-measured not started: it needs ${flagged + fixed} s (its bound ${flagged} s, ${fig('kill_secs')} s of grace, ${fig('remove_secs') + fig('kill_secs')} s for its agent's removal with its grace, ${fig('reserve_secs')} s kept back) and ${life - 40 - take} s are left of the lifetime`)), lines.join('\n'));
  }
  {
    // The clock cannot step: SECONDS set back after aging the container gives nothing back. Mutant: SECONDS in left().
    const { lines } = await ledger(`budget_init\n${standIn}\nplan_cell 1 codex 8192 one paste yes\nage ${t + 1}\nSECONDS=0\nrun_cell 1 cell whole none`, String(life));
    assert.ok(closeOf(lines).startsWith('FAIL: planned 1, not started by the budget 1,'), lines.join('\n'));
  }
  {
    // The bound is ENFORCED: a cell that never ends is ended at its bound (the row's real second; the figures made small),
    // and the line says its code and its limit, nothing about what ended it. Mutant: no timeout (RED in the outer bound).
    const { lines, err } = await ledger(`budget_init\nfirst_secs=0; type_secs=0; turn_secs=0; pace_secs=0; enter_secs=0; ready_secs=0; control_secs=0; extra_secs=1\nplan_cell 1 codex 1500 one paste no\nhang() { node -e 'setInterval(() => {}, 1000)'; }\nrun_cell 1 hang`);
    assert.ok(lines.includes(P('codex: cell 1 ended with 124; its limit 1 s')), `${lines.join('\n')} ${err}`);
    assert.ok(closeOf(lines).includes('the bound: codex has 0 first-attempt records for 1 planned cells') && closeOf(lines).includes('cell 1 ended with exit 124'), lines.join('\n'));
  }
  {
    // A road with no declared bound never starts (the plan's form admits none: the line is the row's own).
    const { lines } = await ledger(`budget_init\necho "plan 1 codex 1500 one bisect no" >> "$cells"\nhalf() { :; }\nrun_cell 1 half`);
    assert.ok(lines.includes(P('codex: not-measured not started: no bound is declared for its road bisect')), lines.join('\n'));
  }
  {
    // The container's age, read from /proc where the row runs (the isolated runner: a container with its own PID 1).
    const r = await run('bash', ['-c', `${fn(ends, 'entry_age')}\nentry_age`]);
    assert.match(r.out, /^\d+$/u); assert.equal(r.code, 0);
  }
});

// Board #285 step B (5) (a), ruling 285-25 (1): long-echo.sh's control line and cell are the lib's control_line and
// product_cell, a REFACTOR (the loop's continue and break become what each function says next: CTRL, CELL). This row
// runs long-echo.sh's WHOLE body under set -euo pipefail, as live-check.sh does, over stand-in readers that answer from
// queues (the last answer repeats; the clock is the row's: 'sleep' steps SECONDS by 400), and holds, per lane, the
// check's exit, the backends' measured records, the agents removed and each not-measured record in order. The
// expected values are those the body printed BEFORE the refactor (main 03a2f029), byte-equal there and after on eleven
// lanes, but for the not-ready word, the gate's own since ruling 285-26 (4) (its own lane); a failing command with no
// handler (the body's generator, the control line's file) still ends the check.
const STAND = [
  "unset SECONDS; SECONDS=0",
  "sleep() { SECONDS=$((SECONDS + 400)); }",
  "# q <name> <default>: the next answer of a queue (the last one repeats).",
  "q() { local f=\"$SD/$1\" l; if [ -s \"$f\" ]; then l=$(head -1 \"$f\"); if [ \"$(wc -l < \"$f\")\" -gt 1 ]; then sed -i 1d \"$f\"; fi; else l=$2; fi; printf '%s' \"$l\"; }",
  "ans() { local a; a=$(q \"$1\" \"$2\"); A_OUT=@{a#* }; [ \"$A_OUT\" != \"$a\" ] || A_OUT=\"\"; return \"@{a%% *}\"; }",
  "tmm() { case $1 in registry) return 0 ;; spawn) ans spawn 0; return $? ;; agent) echo \"remove $3\" >> \"$SD/log\"; return 0 ;; *) echo \"unexpected tmm $*\" >> \"$SD/log\"; return 9 ;; esac; }",
  "agent_ready() { local r=0; ans ready 0 || r=$?; READY_AT=@{A_OUT:-state}; STATE=idle; [ \"$READY_AT\" != state ] || STATE=; return $r; }",
  "put_tap() { echo \"put_tap\" >> \"$SD/log\"; ans put_tap 0; }",
  "tapped() { ans tapped 0; }",
  "live_session() { ans session \"0 s1\" || return $?; printf '%s' \"$A_OUT\"; }",
  "point() { ans point \"0 5\" || return $?; printf '%s' \"$A_OUT\"; }",
  "post() { echo \"post $1 $(head -c 40 \"$2\")\" >> \"$SD/log\"; ans post 0 || return $?; MSG=m1; }",
  "outcome_of() { ans outcome \"0 receipt\"; local r=$?; LAST=$A_OUT; return $r; }",
  "pace() { ans pace 0; }",
  "pane_note() { echo \"pane_note $*\" >> \"$SD/log\"; }",
  "screen_class() { echo no-echo; }",
  "node() {",
  "  if [ \"$1\" = \"$LEJS\" ]; then",
  "    case $2 in",
  "      count) ans count \"0 1\" || return $?; printf '%s' \"$A_OUT\" ;;",
  "      snapshot) ans snapshot \"0 ok\" || return $?; printf '%s' \"$A_OUT\" ;;",
  "      verdict) ans verdict \"0 x\" || return $?; printf '%s' \"$A_OUT\" ;;",
  "      body) ans body 0 || return $?; command node \"$@\" ;;",
  "      *) command node \"$@\" ;;",
  "    esac",
  "  elif [ \"$1\" = -e ] && [[ $2 == *'[...require'* ]]; then ans length 0 || return $?; command node \"$@\"",
  "  else command node \"$@\"; fi",
  "}",
].join('\n').replaceAll('@{', '${');
const WHOLE = ['whole', 'prompts of another line 0', 'prompts without a word of the check 0', "the bounded cross-check agrees: texts 1, the CLI's own by count 0", 'pending no', 'receipt yes', 'unconfirmed no', 'undelivered none', 'receipt read'].join('; ');
const NOPROMPT = ['the tap holds no prompt', 'prompts of another line 0', 'prompts without a word of the check 0', "the bounded cross-check agrees: texts 0, the CLI's own by count 0", 'pending yes', 'receipt no', 'unconfirmed yes', 'undelivered none', 'reported unconfirmed, its row still pending'].join('; ');
const W = `0 ${WHOLE}`;
const LANES: Record<string, [Record<string, string[]>, number, string, string, string[]]> = {
  all_whole: [{ verdict: [W] }, 0, 'codex 7, claude 7, pi 7, omp 7, dsh 7', 'codex claude pi omp dsh', []],
  next_cell: [{ snapshot: ['0 ok', '0 bad', '0 ok'], verdict: [W, '0 not-measured witness: the prompt rows could not be read', '1 ', `0 ${NOPROMPT}`, W] }, 1, 'codex 4, claude 7, pi 7, omp 7, dsh 7', 'codex claude pi omp dsh',
    ['codex snapshot in its 1500 many line', 'codex witness: the prompt rows could not be read in its 8192 one line', 'codex the comparator failed in its 16384 one line']],
  end_backend: [{ post: '0 0 3 0 0 0 0 0 0 0 0 0 1 0 2 0'.split(' '), outcome: ['0 receipt', '0 receipt', '0 receipt', '1 pending', '0 receipt', '1 none', '0 receipt', '2 ', '0 receipt'], pace: '0 0 0 0 0 0 1 0 2 0'.split(' '), tapped: '0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0'.split(' '), verdict: [W] }, 1, 'codex 1, claude 3, omp 1', 'codex claude pi omp dsh',
    ['codex the post failed for its 1500 many line', 'claude not-idle after its 16384 one line', 'pi the room could not be read after its 1500 one line', 'omp the post answered no id for its 1500 many line', 'dsh the body could not be read, so nothing was posted for its 1500 one line']],
  control: [{ spawn: ['1', '0'], ready: ['1', '2', '0'], put_tap: ['0', '0', '1', '0'], session: ['0 s1', '1 ', '0 s1'], point: ['0 5', '0 x', '0 5'], verdict: [W] }, 1, 'pi 6', 'claude pi omp dsh',
    ['codex did-not-start', 'claude not ready: its state could not be read', 'pi the store could not be read before its 1500 one line', "omp the live project's session could not be read", 'dsh no-tap']],
  control2: [{ post: ['2', '1', '0'], outcome: ['0 report', '1 none', '2 ', '0 receipt'], verdict: [W] }, 1, 'dsh 7', 'codex claude pi omp dsh',
    ['codex the body could not be read, so nothing was posted for its control line', 'claude the post answered no id for its control line', 'pi the control line was reported, with no receipt', 'omp the store could not be read']],
  control3: [{ pace: ['1', '2', '0'], count: ['0 0', '1 ', '0 1'], verdict: [W] }, 1, 'dsh 7', 'codex claude pi omp dsh', ['codex not-idle', 'claude the room could not be read', 'pi no-tap', 'omp the tap could not be read']],
  body_fails: [{ body: ['0', '0', '1', '0'], verdict: [W] }, 1, 'codex 2', '', []],
  outcomes: [{ outcome: ['0 receipt', '1 pending', '1 pending', '0 receipt', '1 none', '1 none', '0 receipt', '2 ', '2 ', '0 report', '0 receipt'], verdict: [W] }, 1, 'dsh 7', 'codex claude pi omp dsh',
    ['codex a pending row and no outcome after its 1500 one line', 'claude no fact of the message in the store after its 1500 one line', 'pi the store could not be read after its 1500 one line', 'omp the control line was reported, with no receipt']],
  taps: [{ tapped: '1 0 1 0 0 0 0 0'.split(' '), verdict: [W] }, 1, 'pi 7, omp 7, dsh 7', 'codex claude pi omp dsh', ['codex no-tap before its 1500 one line', 'claude no-tap after its 1500 one line']],
  length_fails: [{ length: ['0', '1', '0'], verdict: [W] }, 1, 'codex 6, claude 7, pi 7, omp 7, dsh 7', 'codex claude pi omp dsh', ['codex the body could not be read in its 1500 many line']],
  // Ruling 285-25 (2), 285-26 (4): long-echo's own not-ready line says the gate's word: an unread screen, an unread state.
  not_ready: [{ ready: ['1 noscreen', '1 noscreen', '2 state', '2 state', '0'], verdict: [W] }, 1, 'pi 7, omp 7, dsh 7', 'codex claude pi omp dsh', ['codex not ready: idle, its screen could not be read', 'claude not ready: its state could not be read']],
  // A directory planted where the control line's file goes: its printf fails with no handler and ends the check, as
  // set -e did in the loop (control_line run inside if or || would go on: the reviewer's and validator's mutant).
  ctl_blocked: [{ _dir: ['ctl'], verdict: [W] }, 1, '', '', []],
};
test('(5a) long-echo.sh through the lib\'s control_line and product_cell: every lane\'s exit, records and removals as before the refactor (#285)', async () => {
  const body = readFileSync(join(repoRoot, 'docker/live/long-echo.sh'), 'utf8');
  const source = '. /usr/local/lib/teammux-live/long-echo-lib.sh';
  assert.ok(body.includes(source));
  for (const [lane, [queues, status, measured, removed, unmeasured]] of Object.entries(LANES)) {
    const d = mkdtempSync(join(tmpdir(), 'le5a-'));
    try {
      const sd = join(d, 'sd'); mkdirSync(sd); mkdirSync(join(d, 'home', '.codex'), { recursive: true });
      writeFileSync(join(d, 'home', '.codex', 'config.toml'), 'x\n');
      for (const [k, v] of Object.entries(queues)) if (k === '_dir') for (const p of v) mkdirSync(join(d, 'le', p), { recursive: true }); else writeFileSync(join(sd, k), `${v.join('\n')}\n`);
      const rw = (t: string) => t.replaceAll('/work/le-tap', join(d, 'tap')).replaceAll('/work/le', join(d, 'le'));
      writeFileSync(join(d, 'lib.sh'), rw(lib));
      writeFileSync(join(d, 'stand.sh'), STAND);
      writeFileSync(join(d, 'body.sh'), rw(body).replace(source, `. ${join(d, 'lib.sh')}; . ${join(d, 'stand.sh')}`));
      writeFileSync(join(d, 'idle.sh'), idleSh);
      const driver = ['set -euo pipefail', 'pi_user() { :; }; omp_user() { :; }', `cfg=${join(d, 'cfg')}`, 'mkdir -p "$cfg"', `. ${join(d, 'idle.sh')}`, `SD=${sd}`, `LEJS=${join(d, 'le', 'long-echo.mjs')}`, `. ${join(d, 'body.sh')}`].join('\n');
      const r = await run('bash', ['-c', driver], { HOME: join(d, 'home') });
      assert.equal(r.code, status, `${lane}: the check's exit`);
      const lines = readFileSync(join(d, 'le', 'cells'), 'utf8').split('\n').filter(Boolean);
      const count = new Map<string, number>();
      for (const l of lines) { const m = /^cell (\S+) /u.exec(l); if (m) count.set(m[1], (count.get(m[1]) ?? 0) + 1); }
      assert.equal([...count].map(([b, k]) => `${b} ${k}`).join(', '), measured, `${lane}: the measured records`);
      assert.deepEqual(lines.filter((l) => l.startsWith('not-measured ')).map((l) => l.slice('not-measured '.length)), unmeasured, `${lane}: the not-measured records`);
      let log = '';
      try { log = readFileSync(join(sd, 'log'), 'utf8'); } catch { /* no write: nothing was removed */ }
      assert.equal(log.split('\n').filter((l) => l.startsWith('remove ')).map((l) => l.slice('remove le'.length)).join(' '), removed, `${lane}: the agents removed`);
      // Every not-measured record is printed by the one print line, and the end's word is the last line on a full run.
      for (const u of unmeasured) assert.ok(r.out.includes(`: not-measured ${u.slice(u.indexOf(' ') + 1)}`), `${lane}: printed ${u}`);
      // Its not-ready lines through long-echo's REAL filter: written whole (ruling 285-26 (4)).
      if (lane === 'not_ready') {
        const out: string[] = []; const want = r.out.split('\n').filter((l) => l.includes('not ready: '));
        const f = lineFilter({ prefix: prefixOf('long-echo'), vocab: vocabulary(scriptsOf('long-echo').map((x) => readFileSync(join(repoRoot, x), 'utf8'))), emit: (t: string) => out.push(t), state: sharedState() });
        for (const l of want) f.push(`${l}\n`);
        f.end();
        assert.equal(want.length, 2); assert.deepEqual(out, want.map((l) => `${l}\n`), 'the gate\'s word passes long-echo\'s filter whole');
      }
      if (lane !== 'body_fails' && lane !== 'ctl_blocked') assert.match(r.out.trimEnd().split('\n').at(-1) ?? '', status === 0 ? /^live-check: long-echo: PASS: / : /^live-check: long-echo: FAIL: /u);
    } finally { rmSync(d, { recursive: true, force: true }); }
  }
});

// Board #285 step B (5), THE WIRING (ruling 285-25 with its additions). The rows below run the lib and long-echo-b.sh
// WHOLE (their heredocs written where the container writes them, the paths moved into a private directory), under
// set -euo pipefail as live-check.sh does, with stand-ins defined after them for what reaches outside (tmm, tmux,
// the gate, the control line). The clock is the row's: 'sleep' steps SECONDS by 400.
const bSh = readFileSync(join(repoRoot, 'docker/live/long-echo-b.sh'), 'utf8');
// The two plans, in their own file since ruling 285-33 (A), sourced after long-echo-b.sh as live-check.sh does.
const planSh = readFileSync(join(repoRoot, 'docker/live/long-echo-plan.sh'), 'utf8');
const stepB = async (body: string, env: Record<string, string> = {}, texts: { lib?: string; b?: string } = {}) => {
  const d = mkdtempSync(join(tmpdir(), 'le285-b5-'));
  try {
    const rw = (t: string) => t.replaceAll('/work/le-tap', join(d, 'tap')).replaceAll('/work/live', join(d, 'live')).replaceAll('/work/le', join(d, 'le'));
    mkdirSync(join(d, 'home', '.codex'), { recursive: true }); writeFileSync(join(d, 'home', '.codex', 'config.toml'), 'x\n');
    mkdirSync(join(d, 'bin'));
    writeFileSync(join(d, 'bin', 'tmm'), `#!/bin/sh\necho "tmm $*" >> ${join(d, 'calls')}\nexit "\${TMM_RC:-0}"\n`, { mode: 0o755 });
    writeFileSync(join(d, 'idle.sh'), idleSh); writeFileSync(join(d, 'lib.sh'), rw(texts.lib ?? lib)); writeFileSync(join(d, 'b.sh'), rw(texts.b ?? bSh)); writeFileSync(join(d, 'plans.sh'), planSh);
    const script = [
      'set -euo pipefail', `cfg=${join(d, 'cfg')}; mkdir -p "$cfg"`, `. ${join(d, 'idle.sh')}`, `. ${join(d, 'lib.sh')}`, `. ${join(d, 'b.sh')}`, `. ${join(d, 'plans.sh')}`,
      'unset SECONDS; SECONDS=0; sleep() { SECONDS=$((SECONDS + 400)); }', `cells=${join(d, 'le', 'cells')}; : > "$cells"; D=${d}`,
      'omp_user() { :; }', rw(body).replaceAll('<D>', d)].join('\n');
    const r = await run('timeout', ['120', 'bash', '-c', script], { HOME: join(d, 'home'), PATH: `${join(d, 'bin')}:${process.env.PATH}`, ...env });
    let calls = ''; let harness = '';
    try { calls = readFileSync(join(d, 'calls'), 'utf8'); } catch { /* none */ }
    // The row's own status lines, apart from the check's streams (validator: they must not share a path).
    try { harness = readFileSync(join(d, 'harness'), 'utf8'); } catch { /* none */ }
    return { lines: r.out.trim().split('\n').filter(Boolean), raw: r.out, err: r.err, code: r.code, calls, harness };
  } finally { rmSync(d, { recursive: true, force: true }); }
};

test('(5) the fresh agent: its home absent before and present after, the gate\'s word, the exact receipt, its pane by the one lookup; codex\'s launch line read (#285)', async () => {
  // Stand-ins: the spawn makes the home (MK=1) and a launch script; the gate answers READY with READY_AT and STATE.
  const stand = (o: { before?: boolean; spawn?: number; mk?: boolean; ready?: number; at?: string; ctrl?: string; pane?: string; launch?: string }) => [
    o.before ? 'mkdir -p "$D/live/.tmm/agents/le-codex-03"' : ':',
    `tmm() { case $1 in registry) return 0 ;; spawn) ${o.mk === false ? '' : 'mkdir -p "$D/live/.tmm/agents/$2"; '}${o.launch === undefined ? '' : `printf '%s' '${o.launch}' > "$D/live/.tmm/agents/$2/launch-$2.sh"; `}return ${o.spawn ?? 0} ;; esac; return 9; }`,
    `agent_ready() { READY_AT=${o.at ?? 'state'}; STATE=${o.at === 'state' ? '' : 'idle'}; return ${o.ready ?? 0}; }`,
    `control_line() { CTRL=${o.ctrl ?? 'reached'}; [ "$CTRL" = reached ] || not_measured "$1" "the control line was reported, with no receipt"; }`,
    o.pane === undefined ? 'gpane() { printf %s %12; }' : `gpane() { return ${o.pane}; }`,
    'n=2; fresh codex 3; echo "FRESH=$FRESH W=$W P=$P"; echo "file $(tr \'\\n\' \'|\' < "$cells")"'].join('\n');
  const cases: [Parameters<typeof stand>[0], string[]][] = [
    [{ launch: "codex -c 'tui.disable_paste_burst=true'" }, [P("le-codex-03: the launch line holds the paste-burst switch: yes"), 'FRESH=ok W=le-codex-03 P=%12', 'file']],
    [{ launch: 'codex' }, [P('le-codex-03: the launch line holds the paste-burst switch: no'), 'FRESH=ok W=le-codex-03 P=%12', 'file']],
    [{}, [P('le-codex-03: the launch line holds the paste-burst switch: could not be read'), 'FRESH=ok W=le-codex-03 P=%12', 'file']],
    [{ before: true }, [P('codex: not-measured its home was there before its spawn'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex its home was there before its spawn|']],
    [{ spawn: 1 }, [P('codex: not-measured did-not-start'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex did-not-start|']],
    [{ ready: 1, at: 'screen' }, [P('timed out after 120 s: le-codex-03 ready'), P('codex: not-measured not ready: idle, its screen not settled'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex not ready: idle, its screen not settled|']],
    [{ ready: 2, at: 'state' }, [P('timed out after 120 s: le-codex-03 ready; room reads asked again 1'), P('codex: not-measured not ready: its state could not be read; room reads asked again 1'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex not ready: its state could not be read|']],
    [{ mk: false }, [P('codex: not-measured its home is not there after its spawn'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex its home is not there after its spawn|']],
    [{ ctrl: 'lost' }, [P('codex: not-measured the control line was reported, with no receipt'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex the control line was reported, with no receipt|']],
    [{ pane: '3' }, [P('codex: not-measured its name did not identify exactly one pane'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex its name did not identify exactly one pane|']],
    [{ pane: '2' }, [P('codex: not-measured the pane list could not be read'), 'FRESH=lost W=le-codex-03 P=', 'file not-measured codex the pane list could not be read|']],
  ];
  for (const [o, want] of cases) {
    const r = await stepB(stand(o));
    assert.deepEqual(r.lines, want, `${JSON.stringify(o)} ${r.err}`);
  }
});

test('(5) the door\'s under-bound candidate: sized from the measured overhead and the widths read at the cell, printed as predicted; an unread width sizes nothing (#285)', async () => {
  // Worked by hand: claude, overhead 269, field 9; the name le-claude-05 (12) against leclaude (8): 4; the pane id %12:
  // 3 x 1 = 3; the pids 12345 and 678: 4 + 2 = 6; the slack 16: 16364 - 269 - 9 - 4 - 3 - 6 - 16 = 16057. dsh: overhead
  // 260, no field; le-dsh-05 (9) against ledsh (5): 4; the same pane and pids: 16364 - 260 - 0 - 4 - 3 - 6 - 16 = 16075.
  const tmux = (win: string) => `tmux() { case "$*" in "display-message -p #{pid}") echo 12345 ;; *pane_pid*) echo 678 ;; *window_index*) echo ${win} ;; *) return 1 ;; esac; }`;
  const codex = await stepB(`${tmux('7')}\nW=le-claude-05; P=%12; under_size claude; echo "len $UNDER_LEN"`);
  assert.deepEqual(codex.lines, [P('claude under-bound candidate: body 16057 characters; predicted command 16348 bytes against the limit 16364 (the overhead 269 measured in the run of 2026-12-13; margins: the context field 9, the name 4, the pane ids 3, the pids 6, the slack 16); read: the name 12 characters, the pane id %12, the server pid 5 digits, the pane pid 3 digits, the window index 7 (not a term: the guard writes the pane id); a candidate below the bound: no threshold is established'), 'len 16057'], codex.err);
  const d = await stepB(`${tmux('7')}\nW=le-dsh-05; P=%12; under_size dsh; echo "len $UNDER_LEN"`);
  assert.equal(d.lines.at(-1), 'len 16075', d.err);
  const unread = await stepB(`${tmux('x')}\nW=le-codex-05; P=%12; under_size codex || echo "unsized $?"`);
  assert.deepEqual(unread.lines, ['unsized 1'], 'a width that is not read sizes nothing and prints no figure');
  // Ruling 285-43 (4): a backend whose deliveries are PASTED gets the same body, by name a reference, and NO
  // predicted command (codex: the same widths as claude's above, so the same 16057). Mutant: the keys form for codex.
  const pastedCodex = await stepB(`${tmux('7')}\nW=le-codex-05; P=%12; under_size codex; echo "len $UNDER_LEN"`);
  assert.deepEqual(pastedCodex.lines, [P("codex under-bound candidate: body 16057 characters, sized as for keys (a reference only: codex's deliveries are pasted, so the size door does not apply and no command is predicted); read: the name 11 characters, the pane id %12, the server pid 5 digits, the pane pid 3 digits, the window index 7"), 'len 16057'], pastedCodex.err);
  // The shell's set of pasted backends is the product's delivery door's (backends/mod.rs Backend::pastes), read from
  // its source: the arms that can answer true for a delivery.
  const mod = readFileSync(join(repoRoot, 'src-tauri/src/backends/mod.rs'), 'utf8');
  const body = mod.slice(mod.indexOf('pub fn pastes(self, door: WriteDoor) -> bool {'), mod.indexOf('pub fn picker_guard('));
  const rust = [...body.matchAll(/Backend::([A-Z][a-z]+) => (?!false)/gu)].map((m) => m[1].toLowerCase()).sort();
  const shell = /pasted\(\) \{ case \$1 in ([a-z|]+)\) return 0/u.exec(bSh)?.[1].split('|').sort();
  assert.deepEqual([rust, shell], [['codex', 'pi'], ['codex', 'pi']]);
});

// Ruling 285-43 (5): the body generator at a length a little above its marker's gives exactly that many characters
// with the marker whole (so the one predicate for 'a prompt of this line' finds it), and a length below the marker's
// is refused by name, nothing written.
test('(5) the body generator: 40 characters hold the marker whole; a length below the marker\'s is refused by name (#285)', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'le285-body-'));
  try {
    const file = heredoc(lib, 'long-echo.mjs', dir);
    const m = 'LE279-codex-40-one-t26';
    const at40 = await run(process.execPath, [file, 'body', m, '26', '40', 'one']);
    assert.deepEqual([at40.code, [...at40.out].length, at40.out.startsWith(m)], [0, 40, true], at40.err);
    assert.equal(at40.out, 'LE279-codex-40-one-t26 reply with the si');
    const below = await run(process.execPath, [file, 'body', m, '26', '21', 'one']);
    assert.deepEqual([below.code, below.out, below.err], [2, '', "the length 21 is below the marker's 22\n"]);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('(5) the screen fact: positive only, through the one pane id, a capture\'s status before its bytes (#285)', async () => {
  // Ruling 285-26 (3): a WHOLE token of THIS cell; an embedded tag and another cell's marker are not seen (validator).
  for (const [cap, want] of [['echo "x t05n00012 y"', 'tag seen in final viewport'], ['echo "x LE279-codex-1500-one-t05 y"', 'tag seen in final viewport'], ['echo "x t06n00012"', 'not seen in final viewport'],
    ['echo "xt05n123456"', 'not seen in final viewport'], ['echo "LE279-omp-1500-many-t05"', 'not seen in final viewport'], ['echo "LE279-codex-1500-one-t05x"', 'not seen in final viewport'], ['echo "t05n00012"; return 1', 'viewport unreadable']]) {
    const r = await stepB(`tmux() { ${cap}; }\ntag=05; marker=LE279-codex-1500-one-t05; P=%12; viewport "codex 1500"`);
    assert.deepEqual(r.lines, [P(`codex 1500: the screen: ${want}`)], r.err);
  }
});

test('(5) the extra Enter\'s ONE predicate on a product cell: both unconfirmed words are eligible, whole; the door\'s refusal and every other word by name (#285)', async () => {
  const facts = (w: string) => `the tap holds no prompt; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 0, the CLI's own by count 0; ${w}`;
  const cases: [string, string][] = [
    // Eligible: the quiet window is reached (its wait made to fail here, so the line names it and no key follows).
    [facts('pending yes; receipt no; unconfirmed yes; undelivered none; reported unconfirmed, its row still pending'), 'no extra Enter: the tap could not be read in the quiet window'],
    [facts('pending no; receipt no; unconfirmed yes; undelivered none; reported unconfirmed; no pending row'), 'no extra Enter: the tap could not be read in the quiet window'],
    [facts('pending no; receipt no; unconfirmed no; undelivered door refused 16653 16364; door refused: its command is 16653 bytes; the limit 16364'), 'no extra Enter: the product refused the line at its door'],
    [facts('pending no; receipt no; unconfirmed no; undelivered another reason; reported undelivered: another reason'), 'no extra Enter: the store said reported undelivered: another reason'],
    [facts('pending no; receipt no; unconfirmed yes; undelivered none; reported unconfirmed; no pending row; x'), 'no extra Enter: the store said reported unconfirmed; no pending row; x'],
    ['whole; prompts of another line 0; pending no; receipt yes; unconfirmed no; undelivered none; receipt read', 'no extra Enter: the tap holds a prompt of the line'],
  ];
  for (const [rec, want] of cases) {
    const r = await stepB(`RECORD_AT=0; IDLE=0; SENT=0; tag=05; marker=m; since=0; MSG=m1; echo ${JSON.stringify(`cell codex ${rec}`)} >> "$cells"\npane_fit() { return 0; }; await() { return 2; }; tool_type() { echo KEY; return 0; }\nextra_enter codex le-codex-05 %12 1500 one "the post's answer" "$D/le/m.line" msg:m1\necho "file $(tail -n 1 "$cells")"`);
    assert.deepEqual(r.lines, [P(`codex 1500 one: ${want}`), 'file enter codex 05 none'], `${rec} ${r.err}`);
  }
  // A not-measured first attempt (a pending row and no outcome) is not eligible, by its words.
  const nm = await stepB(`RECORD_AT=0; IDLE=0; tag=05; marker=m; since=0; echo "not-measured codex a pending row and no outcome after its 1500 one line" >> "$cells"\nextra_enter codex le-codex-05 %12 1500 one "the post's answer" "$D/le/m.line" msg:m1`);
  assert.deepEqual(nm.lines, [P('codex 1500 one: no extra Enter: the first attempt was not measured: a pending row and no outcome after its 1500 one line')], nm.err);
});

test('(5) a check takes ONE part of its plan: the part read once before anything starts; the plans\' parts in order, each cell once, its number its line\'s; a failed removal fails the run beside a clean close (#285)', async () => {
  // The plans as data: every line of the closed form, the parts 1..Q in the plan's order, the agents' names distinct.
  for (const [plan, cells, parts] of [['ends_plan', 12, 5], ['roads_plan', 25, 10]] as [string, number, number][]) {
    const r = await stepB(`${plan}`);
    assert.equal(r.lines.length, cells, plan);
    const ps = r.lines.map((l) => { assert.match(l, /^[a-z]+ [1-9]\d* (one|many) (product|under|paste|keys) (yes|no) [1-9]\d*$/u, l); return Number(l.split(' ')[5]); });
    assert.deepEqual([...new Set(ps)], Array.from({ length: parts }, (_, i) => i + 1), `${plan}: parts 1..${parts}, in order`);
    assert.deepEqual(ps, [...ps].sort((a, b) => a - b), `${plan}: a part's cells stand together in the plan's order`);
    // Ruling 285-36 (2): the size settled by run 1's first record: no part holds more than three cells.
    for (const p of new Set(ps)) assert.ok(ps.filter((x) => x === p).length <= 3, `${plan}: part ${p} holds ${ps.filter((x) => x === p).length} cells`);
    const names = await stepB(`k=0; while read -r b _; do k=$((k + 1)); agent_name "$b" "$k"; echo; done < <(${plan})`);
    assert.equal(new Set(names.lines).size, cells, `${plan}: one agent name a cell`);
  }
  // The part: absent, not digits, 0 and one past the last: the check ends by name and nothing starts.
  // Ruling 285-26 (2): a closed set of strings: a wider number, a sign, a leading zero, an empty word are each refused.
  for (const part of [undefined, 'x', '0', '6', '', '99999999999999999999', '9223372036854775808', '+1', '-1', '01', ' 1', '1\n2', '2\n', '1\njunk', 'junk\n2', '\n1']) {
    // Run as the check itself: its lines carry ITS prefix, the one the runner's filter admits.
    const r = await stepB('step_b ends_plan "a skip"', { check: 'long-echo-ends', TMM_LIVE_LIFETIME_S: '2700', ...(part === undefined ? {} : { TMM_LIVE_PART: part }) });
    assert.deepEqual(r.lines, ['live-check: long-echo-ends: FAIL (the part could not be read: one of 1 to 5 is the runner\'s second argument)'], `${part} ${r.err}`);
    assert.equal(r.code, 1); assert.equal(r.calls, '');
  }
  // Part 2 of a tiny plan: only its cells are planned, numbered by their lines; the cell stand-in writes one record; the
  // removal of each cell's agent; with TMM_RC=1 the removal fails, the close still passes, the exit is 1.
  const tiny = 'tiny() { printf "%s\\n" "codex 1500 one paste no 1" "omp 1500 one paste no 2" "omp 1500 many paste no 2"; }\ncell_unit() { echo "cell $1 whole; x" >> "$cells"; }\nentry_age() { echo 40000; }';
  for (const [rc, code, removal] of [['0', 0, []], ['1', 1, [P('agent le-omp-02: its removal ended with 1; its limit 60 s'), P('agent le-omp-03: its removal ended with 1; its limit 60 s')]]] as [string, number, string[]][]) {
    const run2 = await stepB(`${tiny}\nstep_b tiny "pi: not in this plan"`, { check: 'long-echo-roads', TMM_LIVE_LIFETIME_S: '2700', TMM_LIVE_PART: '2', TMM_RC: rc });
    assert.equal(run2.code, code, `${rc} ${run2.err}`);
    // Every line carries the check's own prefix; below, read with the rows' common one.
    assert.ok(run2.lines.every((l) => l.startsWith('live-check: long-echo-roads: ')), run2.lines.join('\n'));
    const r = { ...run2, lines: run2.lines.map((l) => l.replace('live-check: long-echo-roads: ', 'live-check: long-echo: ')) };
    assert.equal(r.lines[0], P('part 2 of 2: 2 cells'), 'a valid part\'s FIRST own line');
    assert.ok(r.lines.includes(P("the CLI's own record is not read")), r.lines.join('\n'));
    assert.deepEqual(r.lines.filter((l) => l.includes('ledger: planned')), [P('ledger: planned 2: omp 1500 one paste'), P('ledger: planned 3: omp 1500 many paste')]);
    assert.deepEqual(r.lines.filter((l) => l.includes('its removal')), removal);
    assert.match(r.lines.at(-1) ?? '', /^live-check: long-echo: PASS: planned 2, not started by the budget 0, first-attempt records 2 /u, r.lines.join('\n'));
    assert.equal(r.calls, 'tmm agent remove le-omp-02 --project live\ntmm agent remove le-omp-03 --project live\n', 'removal exactly for the cells whose child was launched');
  }
});

test('(5) cell_unit: the fresh agent, then the cell by its road, the extra Enter with its road\'s edge, body and outcome when flagged, the screen (#285)', async () => {
  const stubs = 'fresh() { FRESH=${FR:-ok}; W=le-$1-$2; P=%12; }\nproduct_cell() { marker=m; MSG=m1; echo "product $*"; }\ntool_cell() { marker=m; echo "tool $*"; }\nextra_enter() { echo "enter $*"; }\nviewport() { echo "screen $*"; }\nunder_size() { UNDER_LEN=16057; }\nn=4';
  const cases: [string, string[]][] = [
    ['cell_unit codex 8192 one product yes', ['product codex le-codex-5 8192 one yes', "enter codex le-codex-5 %12 8192 one the post's answer <le>/m.line msg:m1", 'screen codex 8192 one']],
    ['cell_unit codex 16364 one under no', ['product codex le-codex-5 16057 one yes', 'screen codex 16057 one']],
    // Ruling 285-40 (2): the plan's shape is passed to the tool cell, and its decision and screen lines carry it.
    ['cell_unit claude 65536 one keys yes', ['tool claude le-claude-5 %12 65536 keys one', 'enter claude le-claude-5 %12 65536 one keys the first typing reply <le>/m.tool tool', 'screen claude 65536 one']],
    // Board #285 C2: an omp cell's home fact first (no home and no workspace in this row: could not be read).
    ['cell_unit omp 16384 many paste yes', [P("le-omp-5: the home's config.yml could not be read; the workspace's .omp/config.yml could not be read"), 'tool omp le-omp-5 %12 16384 paste many', 'enter omp le-omp-5 %12 16384 many paste the first typing reply <le>/m.tool tool', 'screen omp 16384 many']],
    ['cell_unit dsh 16384 one paste no', ['tool dsh le-dsh-5 %12 16384 paste one', 'screen dsh 16384 one']],
    ['FR=lost cell_unit codex 1500 one product yes', []],
  ];
  for (const [call, want] of cases) {
    const r = await stepB(`${stubs}\n${call.replace('FR=lost ', 'FR=lost; ')}`);
    assert.deepEqual(r.lines.map((l) => l.replace(/\S*\/le\//gu, '<le>/')), want, `${call} ${r.err}`);
  }
});

// Ruling 285-40 (2) with its precisions (a) to (d): a MANY-line body by KEYS is refused where its plan line is read and
// the run FAILS by name before any cell starts; the tool cell types the body the plan's shape asks for, byte for byte
// the product cell's of the same backend, length, shape and tag, its line ends counted from the bytes the typing
// program is given; the judge's word for those line ends kept and dropped.
test('(5) a many-line body: refused by keys where the plan is read, the run failing before any cell; by paste the product cell\'s own body, its line ends counted (#285, ruling 285-40)', async () => {
  // The planted plan: a good line in the same part before it; the FAIL line is the lib's own bad, its real prefix.
  // Mutant: the refusal in cell_unit (a cell would start).
  const plant = 'planted() { printf "%s\\n" "codex 1500 one paste no 1" "omp 1500 many keys no 1"; }\ncell_unit() { echo "cell $*" >> <D>/harness; }\nentry_age() { echo 40000; }';
  const r = await stepB(`${plant}\nstep_b planted`, { check: 'long-echo-roads', TMM_LIVE_LIFETIME_S: '2700', TMM_LIVE_PART: '1' });
  assert.equal(r.code, 1, r.err);
  assert.equal(r.lines.at(-1), "live-check: long-echo-roads: FAIL (the plan's line 2: a many-line body is typed by paste only, never by keys)", r.lines.join('\n'));
  assert.deepEqual([r.harness, r.calls], ['', ''], 'no cell started, no agent spawned, nothing typed');
  assert.ok(!r.lines.some((l) => /PASS|ledger [0-9]+ start/u.test(l)), r.lines.join('\n'));
  // The bodies the two cells write, with the tap made unreadable right after so neither cell goes further.
  const bodies = await stepB([
    'tapped() { return 1; }',
    'n=24; tool_cell omp le-omp-25 %12 16384 paste many; cp "$D/le/LE279-omp-16384-many-t25.tool" "$D/tool"',
    'n=24; product_cell omp le-omp-25 16384 many yes; cp "$D/le/LE279-omp-16384-many-t25.sent" "$D/product"',
    'n=21; tool_cell codex le-codex-22 %12 2640 keys one; cp "$D/le/LE279-codex-2640-one-t22.tool" "$D/one"',
    'lf() { node -e \'const b = require("node:fs").readFileSync(process.argv[1]); let k = 0; for (const x of b) if (x === 10) k += 1; process.stdout.write(`${b.length} bytes, ${k} line ends`);\' "$1"; }',
    'echo "tool $(lf "$D/tool")"; echo "product $(lf "$D/product")"; echo "one $(lf "$D/one")"; cmp -s "$D/tool" "$D/product" && echo "the same bytes"'].join('\n'));
  // Worked by hand: the head 'LE279-omp-16384-many-t25 reply ... filler:' is 84 characters and one word makes the first
  // line 94; every later line is a line end and ten words of 9 with nine blanks, 100 bytes; 16384 - 94 = 16290 = 162 x
  // 100 + 90, the last part opening with its line end: 163 line ends. The one-line body has none.
  const ends = bodies.lines.filter((l) => /^(tool|product|one) /u.test(l) || l === 'the same bytes');
  assert.deepEqual(ends, ['tool 16384 bytes, 163 line ends', 'product 16384 bytes, 163 line ends', 'one 2640 bytes, 0 line ends', 'the same bytes'], bodies.lines.join('\n'));
  // The judge's word, no stamp (a tool-typed line), for the many-line body with its line ends KEPT, as the CR a paste
  // sends, joined by a blank, and removed: the record can be read by these words. Dropped line ends, with or without a
  // blank in their place, get ONE word (the canonical form drops white space), so the word does not tell those two apart.
  const dir = mkdtempSync(join(tmpdir(), 'le285-many-'));
  try {
    const mod = await import(heredoc(lib, 'long-echo.mjs', dir));
    const body = 'LE279-omp-1500-many-t25 reply with the single word ok; the rest is numbered filler: t25n00001\nt25n00002 t25n00003\nt25n00004';
    const word = (t: string) => mod.verdict([t], body, 'LE279-omp-1500-many-t25', '25', new Map(), false).split(';')[0];
    assert.deepEqual([body, body.replaceAll('\n', '\r'), body.replaceAll('\n', ' '), body.replaceAll('\n', '')].map(word), ['whole', 'whole canon line-ends', 'whole canon wrapped-newline', 'whole canon wrapped-newline']);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

// Ruling 285-39 (B)(i): after a sight, a PRODUCT cell's word carries the verdict's four facts from its one read; a tool
// cell's has none; a verdict line without them says so. Mutant: the word alone (the line before the ruling).
test('(5) the sight\'s line: a product cell\'s word with the verdict\'s four facts, a tool cell\'s word alone (#285, ruling 285-39 (B)(i))', async () => {
  const facts = 'pending no; receipt yes; unconfirmed yes; undelivered none';
  for (const [outcome, v, want] of [
    ['msg:m1', `whole; prompts of another line 0; the bounded cross-check agrees: texts 1, the CLI's own by count 0; ${facts}; receipt read; reported unconfirmed beside it (a late echo)`, `whole; ${facts}`],
    ['msg:m1', 'whole; prompts of another line 0', "whole; the four facts not in the verdict's line"],
    ['msg:m1', `not-measured tap-missed: receipt read and the tap holds no prompt of its line; ${facts}`, `not judged: tap-missed: receipt read and the tap holds no prompt of its line; ${facts}`],
    ['tool', 'whole; prompts of another line 0; its turn after the prompt: completed', 'whole'],
  ]) {
    const r = await stepB(`await() { return 0; }\nnode() { case "$2" in snapshot) echo ok ;; verdict) echo ${JSON.stringify(v)} ;; *) command node "$@" ;; esac; }\nmarker=m; tag=05; SINCE=0; BODY_FILE=x; OUTCOME=${outcome}; session=s1\nsighted omp le-omp-05 enter; echo "judged $JUDGED"`);
    assert.deepEqual(r.lines, [`judged ${want}`], `${outcome} ${v} ${r.err}`);
  }
});

// Board #285 C2 (ruling 285-51 (5) with note 943): the omp home's paste threshold in three closed answers, by the
// key's name and a count, never the file's content; and the workspace's project-layer file, which outranks the home.
test('(5) the omp home fact: holds the threshold once at 0, does not (another value, twice, absent), or could not be read; the project layer named (#285 C2)', async () => {
  const home = '<D>/live/.tmm/agents/le-omp-07';
  const fact = (setup: string) => stepB(`mkdir -p ${home}\n${setup}\nW=le-omp-07; omp_home_fact`);
  const cases: [string, string][] = [
    [`printf 'paste:\\n  largeMenuThreshold: 0\\n' > ${home}/config.yml`, "holds paste.largeMenuThreshold once, the renderer's 0"],
    [`printf 'modelRoles:\\n  default: x/y\\npaste:\\n  largeMenuThreshold: 0\\n' > ${home}/config.yml`, "holds paste.largeMenuThreshold once, the renderer's 0"],
    [`printf 'paste:\\n  largeMenuThreshold: 100\\n' > ${home}/config.yml`, "does not hold paste.largeMenuThreshold once at the renderer's 0"],
    [`printf 'paste:\\n  largeMenuThreshold: 0\\n  largeMenuThreshold: 0\\n' > ${home}/config.yml`, "does not hold paste.largeMenuThreshold once at the renderer's 0"],
    [`printf 'plan:\\n  enabled: false\\n' > ${home}/config.yml`, "does not hold paste.largeMenuThreshold once at the renderer's 0"],
    [':', 'could not be read'],
    // A config.yml that is there and is not a file (validator's plant): grep prints 0 and ends 2: never 'does not'.
    [`mkdir -p ${home}/config.yml`, 'could not be read'],
  ];
  for (const [setup, word] of cases) {
    const r = await fact(setup);
    assert.deepEqual(r.lines, [P(`le-omp-07: the home's config.yml ${word}; the workspace's .omp/config.yml absent`)], `${setup} ${r.err}`);
  }
  const proj = await fact(`printf 'paste:\\n  largeMenuThreshold: 0\\n' > ${home}/config.yml; mkdir -p <D>/live/.omp; : > <D>/live/.omp/config.yml`);
  assert.deepEqual(proj.lines, [P("le-omp-07: the home's config.yml holds paste.largeMenuThreshold once, the renderer's 0; the workspace's .omp/config.yml present")], proj.err);
});

test('(5) the preflight: every line the tool printed in these rows passes the runner\'s REAL filter whole for both step B checks; no printed figure is joined to a letter (#285)', () => {
  // The whole text of the two files' printing lines, read as the closed form: an expansion beside a letter or a digit
  // in a printed string ('${t}s' was one, the reviewer's carry) fails by name. Mutant: the await's old line, RED.
  const printing = [...lib.split('<<\'JS\'')[0].split('\n'), ...lib.split('\nJS\n').slice(1).join('\n').split('\n'), ...bSh.split('\n')].filter((l) => /\b(say|ok|bad|not_measured|verdict_line) "/u.test(l) && !l.trim().startsWith('#'));
  assert.ok(printing.length > 40, String(printing.length));
  for (const l of printing) assert.ok(!/(\$\{[A-Za-z_][^}]*\}|\$\(\([^)]*\)\))[A-Za-z0-9]/u.test(l), `a figure joined to a letter: ${l.trim()}`);
  assert.ok(PRINTED.size > 60, `the rows printed ${PRINTED.size} lines`);
  for (const check of BUDGETED) {
    const vocab = vocabulary(scriptsOf(check).map((f) => readFileSync(join(repoRoot, f), 'utf8')));
    const out: string[] = [];
    const f = lineFilter({ prefix: prefixOf(check), vocab, emit: (t: string) => out.push(t), state: sharedState() });
    // The older rows' stand-in agents are named as long-echo names its own (lecodex2); step B's checks name theirs
    // le-<backend>-<NN> (agent_name), so those names are given that form here; every other byte is as printed.
    const sent = [...PRINTED].map((l) => l.replace('live-check: long-echo: ', `live-check: ${check}: `).replace(/\ble(codex|claude|omp|pi|dsh)\d*\b/gu, 'le-$1-07'));
    for (const l of sent) f.push(`${l}\n`);
    f.end();
    const cut = out.filter((l) => l.includes('…')).map((l) => l.trim()).join('\n');
    assert.deepEqual({ lines: f.counts.lines, tokens: f.counts.tokens }, { lines: 0, tokens: 0 }, `${check}:\n${cut}`);
    assert.deepEqual(out, sent.map((l) => `${l}\n`), `${check}: every line written whole`);
  }
});

test('(5) the runner: the part by name to the two budgeted checks only, refused by name for any other; long-echo-b.sh in their vocabulary alone; the image and live-check.sh wire them (#285)', async () => {
  const e = (check: string, part?: string) => liveRunArgs({ image: 'i', env: {}, check, part }).args.filter((a, i, all) => all[i - 1] === '-e');
  for (const check of BUDGETED) {
    assert.deepEqual(e(check, '2'), [`TMM_LIVE_LIFETIME_S=${LIFETIME_S}`, 'TMM_LIVE_PART=2'], check);
    assert.deepEqual(e(check), [`TMM_LIVE_LIFETIME_S=${LIFETIME_S}`], `${check}: no part given, none passed (the check ends by name)`);
    assert.equal(partRefusal(check, '2'), null);
    assert.deepEqual(scriptsOf(check).slice(-2), ['docker/live/long-echo-b.sh', 'docker/live/long-echo-plan.sh']);
  }
  assert.equal(partRefusal('long-echo', '2'), "[live] a part is taken only by long-echo-ends and long-echo-roads: 'long-echo' was given one; nothing was started");
  assert.equal(partRefusal('long-echo', undefined), null);
  // Ruling 285-26 (2): the runner's positions; every argument it does not know is refused before the build.
  assert.deepEqual(positions(['long-echo', '-1']), { check: 'long-echo', part: '-1', refused: "[live] a part is taken only by long-echo-ends and long-echo-roads: 'long-echo' was given one; nothing was started" });
  assert.equal(positions(['long-echo-ends', '-1']).refused, "[live] 'long-echo-ends' takes one part of its plan, exactly one of 1, 2, 3, 4, 5; that was not one; nothing was started");
  assert.equal(positions(['long-echo-roads']).refused, "[live] 'long-echo-roads' takes one part of its plan, exactly one of 1, 2, 3, 4, 5, 6, 7, 8, 9, 10; none was given; nothing was started");
  for (const part of ['0', '11', '01', '+1', '', '99999999999999999999']) assert.ok(positions(['long-echo-roads', part]).refused, part);
  assert.equal(positions(['long-echo-roads', '10']).refused, null);
  assert.equal(positions(['long-echo-ends', '1', 'x']).refused, '[live] one check and at most one part are taken; 1 more arguments were given; nothing was started');
  assert.deepEqual(positions([]), { check: 'smoke', part: undefined, refused: null });
  assert.equal(positions(['kiro-v3', '--turns']).refused, null);
  assert.match(positions(['--keep', 'smoke']).refused ?? '', /^\[live\] unknown check '--keep'/u);
  // The runner's Q of each check is its plan's last part.
  for (const [check, plan] of [['long-echo-ends', 'ends_plan'], ['long-echo-roads', 'roads_plan']]) {
    const r = await stepB(`${plan} | awk 'END { print $6 }'`);
    assert.deepEqual(r.lines, [String(PARTS[check as keyof typeof PARTS])], check);
  }
  assert.ok(!e('long-echo', '2').some((a) => a.startsWith('TMM_LIVE_PART')), 'never passed to another check');
  for (const check of ['smoke', 'long-echo', 'ctx-echo', 'pi', 'restore-evidence', 'kiro-v3']) assert.ok(!scriptsOf(check).includes('docker/live/long-echo-b.sh') && !scriptsOf(check).includes('docker/live/long-echo-plan.sh'), check);
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  assert.ok(live.includes('if [ "$check" = long-echo-ends ] || [ "$check" = long-echo-roads ]; then\n  . /usr/local/lib/teammux-live/long-echo-lib.sh\n  . /usr/local/lib/teammux-live/long-echo-b.sh\n  . /usr/local/lib/teammux-live/long-echo-plan.sh\n'), 'one block sources the three files');
  assert.match(live, /\|long-echo\|long-echo-ends\|long-echo-roads\|/u);
  assert.match(readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8'), /^COPY docker\/live\/long-echo-b\.sh \/usr\/local\/lib\/teammux-live\/\nCOPY docker\/live\/long-echo-plan\.sh \/usr\/local\/lib\/teammux-live\/$/mu);
});

// Ruling 285-26 (1) with its additions: THE REAL CHILD PATH. step_b to run_cell to cell_unit to fresh, the real functions
// in run_cell's real child, once for EVERY ROAD the plans hold (product, under, paste, keys), each flagged; inert doors
// only (tmm, tmux, the typing program's and the comparator's answers, the tap and the store's readers), defined as
// functions the parent exports like the check's own, with literal paths and NO export of any figure. stdout and stderr
// through the runner's REAL filter. Then GENERATED mutants: each exported name, its export removed alone; every one the
// child reads turns the run red, and their number is asserted.
const doors = (d: string) => [
  `tmm() { case "$1 $2" in "registry save") return 0 ;; "spawn "*) mkdir -p "${d}/live/.tmm/agents/$2"; printf x > "${d}/live/.tmm/agents/$2/launch-$2.sh"; return 0 ;; "agent list") printf '{"panes":"ok","agents":[{"name":"%s","state":"idle"}]}' "$W" ;; *) return 9 ;; esac; }`,
  `tmux() { case "$*" in "display-message -p #{pid}") echo 12345 ;; *"#{pane_pid}") echo 678 ;; *"#{window_index}") echo 3 ;; *"#{window_name} #{pane_in_mode}") echo "$W 0" ;; capture-pane*) echo "x \${marker:-none} y" ;; "list-panes -a -F #{pane_id} #{&&:"*) echo "%12 1" ;; "list-panes -a -F #{pane_id} #{window_name}") echo "%12 $W" ;; *) return 1 ;; esac; }`,
  `mkdir -p "$cfg/agent-notifications"; printf '%s\\n' 'IFS= read -r payload || true' > "$cfg/agent-notifications/tmux-mobile-agent-notify"`,
  'live_session() { echo s1; }; point() { echo 5; }; post() { MSG=m1; return 0; }; outcome_of() { LAST=receipt; return 0; }',
  `node() { [ "$1" != --no-warnings ] || shift; case "$1 $2" in "${d}/le/long-echo.mjs count") echo 1 ;; "${d}/le/long-echo.mjs snapshot") echo ok ;; "${d}/le/long-echo.mjs line") echo yes ;; "${d}/le/long-echo.mjs rows") echo 1 ;; "${d}/le/long-echo.mjs turn") echo completed ;; "${d}/le/long-echo.mjs verdict") verdict_of "$@" ;; "${d}/le/type.mjs plan") echo 1 ;; "${d}/le/type.mjs paste") echo "typed paste" ;; "${d}/le/type.mjs keys") echo "typed keys 1" ;; *) command node "$@" ;; esac; }`,
  // The codex product cell's record: no prompt of the line, reported unconfirmed: ELIGIBLE, so its extra Enter runs.
  `verdict_of() { case "$*" in *LE279-codex-1500-one-t01*) echo "the tap holds no prompt; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 0, the CLI's own by count 0; pending yes; receipt no; unconfirmed yes; undelivered none; reported unconfirmed, its row still pending" ;; *) echo "whole; prompts of another line 0; the bounded cross-check agrees: texts 1, the CLI's own by count 0" ;; esac; }`,
  'roads4() { printf "%s\\n" "codex 1500 one product yes 1" "codex 16364 one under yes 1" "claude 1500 one paste yes 1" "dsh 1500 one keys yes 1"; }',
].join('\n');
// As measured on this tree: the 14 names the child reads; the others the two files export (again_store, again_room: set
// afresh at the top of every stage; reserve_secs, kill_secs, remove_secs, extra_secs: the budget's, read by the parent).
const MEASURED_CHILD_NAMES = ['pace_secs', 'helper', 'tap', 'outcome_secs', 'control_secs', 'first_secs', 'type_secs', 'turn_secs', 'enter_secs', 'ready_secs', 'door_limit', 'door_slack', 'check', 'cfg'];
const realChild = (texts: { lib?: string; b?: string } = {}) => stepB(`c=$check; unset check; check=$c\n${doors('<D>')}\n( step_b roads4 ) || echo "exit $?" >> <D>/harness\necho "file $(grep -c ' finished$' "$cells") finished" >> <D>/harness`, { check: 'long-echo-roads', TMM_LIVE_LIFETIME_S: '2700', TMM_LIVE_PART: '1' }, texts);
test('(5) the real child on every road: step_b, run_cell, cell_unit, fresh, with no figure exported but where it is defined; generated mutants (#285)', async () => {
  const r = await realChild();
  assert.equal(r.harness, 'file 4 finished\n', `the check ended 0, four cells finished: ${r.harness}\n${r.lines.join('\n')}\n${r.err}`);
  // EVERY line the check wrote, stdout whole and unfiltered by the row (a line without the prefix fails below).
  const own = r.lines;
  for (const want of ['part 1 of 1: 4 cells', 'ledger: planned 2: codex the bound 16364 (its body sized at the cell) one under, flagged for the extra Enter', 'le-codex-01: the launch line holds the paste-burst switch: no', "codex under-bound candidate: body 16057 characters, sized as for keys (a reference only: codex's deliveries are pasted"]) assert.ok(own.some((l) => l.startsWith(`live-check: long-echo-roads: ${want}`)), `${want}\n${own.join('\n')}`);
  assert.equal(own.filter((l) => / the screen: tag seen in final viewport$/u.test(l)).length, 4, own.join('\n'));
  assert.equal(own.filter((l) => /: no extra Enter: the tap holds a prompt of the line$/u.test(l)).length, 3, own.join('\n'));
  // The eligible one (no prompt, reported unconfirmed): its quiet window ran, and the sight's edge is the post's answer.
  // Ruling 285-35: a FIGURE THE ROW DOES NOT OWN is asserted by its FORM, never its value. Its seconds are two reads of
  // bash's own counter in run_cell's real child, a new shell whose clock the row's stand-in sleep does not reach (a red
  // seen once printed 1 s where 0 s was asserted). The only such figure in this row's expected lines; every other figure
  // in them comes from the row's stand-ins or the plan.
  // Ruling 285-39 (B)(i): a PRODUCT cell's sight carries the verdict's four facts beside its word.
  assert.equal(own.filter((l) => /^live-check: long-echo-roads: codex 1500 one: no extra Enter: a prompt of the line first seen [0-9]+ s since the post's answer, with no key: the tap holds no prompt; pending yes; receipt no; unconfirmed yes; undelivered none$/u.test(l)).length, 1, own.join('\n'));
  assert.match(own.at(-1) ?? '', /^live-check: long-echo-roads: PASS: planned 4, not started by the budget 0, first-attempt records 4 \(measured 4, not measured 0\)/u);
  // The check's RAW stdout and stderr through the real filter, each its own stream with one shared state as the runner
  // does: every stdout line written whole, nothing withheld, stderr empty (a shell's own error line has no prefix).
  const vocab = vocabulary(scriptsOf('long-echo-roads').map((x) => readFileSync(join(repoRoot, x), 'utf8')));
  const out: string[] = []; const state = sharedState();
  const fo = lineFilter({ prefix: prefixOf('long-echo-roads'), vocab, emit: (t: string) => out.push(t), state });
  const fe = lineFilter({ prefix: prefixOf('long-echo-roads'), vocab, emit: (t: string) => out.push(t), state });
  fo.push(r.raw); fo.end(); fe.push(r.err); fe.end();
  assert.deepEqual({ out: fo.counts, err: fe.counts, stderr: r.err }, { out: { lines: 0, tokens: 0 }, err: { lines: 0, tokens: 0 }, stderr: '' }, out.filter((l) => l.includes('…')).join(''));
  assert.deepEqual(out.join(''), r.raw, 'every stdout line written whole');
  // GENERATED: every name the two files export at their top, and run_cell's own list, each removed alone.
  const top = (t: string) => [...t.matchAll(/^ {2}export ([a-z_]+=[^\n]*)$/gmu)].flatMap((m) => [...m[1].matchAll(/([a-z_]+)=/gu)].map((x) => x[1]));
  const listLine = /^ {4}export check cfg$/mu;
  assert.match(bSh, listLine);
  const names = [...top(lib).map((n) => ['lib', n]), ...top(bSh).map((n) => ['b', n]), ...['check', 'cfg'].map((n) => ['list', n])];
  const red: string[] = [];
  for (const [where, n] of names) {
    const cut = (t: string) => t.replace(new RegExp(`^( {2})export ((?:[a-z_]+=\\S* )*)${n}=`, 'mu'), `$1export $2_unexported_${n}=0; ${n}=`);
    const texts = where === 'lib' ? { lib: cut(lib) } : where === 'b' ? { b: cut(bSh) } : { b: bSh.replace(listLine, `    export ${['check', 'cfg'].filter((x) => x !== n).join(' ')}`) };
    const m = await realChild(texts);
    if (m.harness !== 'file 4 finished\n') red.push(n);
  }
  // Read by the child (each RED), as measured; the rest are the parent's alone (the budget's and the close's).
  assert.deepEqual(red, MEASURED_CHILD_NAMES, `red: ${red.join(' ')}`);
  assert.equal(red.length, 14);
  assert.deepEqual(names.map(([, n]) => n).filter((n) => !red.includes(n)), ['again_store', 'again_room', 'reserve_secs', 'kill_secs', 'remove_secs', 'extra_secs'], 'the exported names the child does not read');
});

test('(5) one rule for the child\'s names: every figure at the top of the lib and long-echo-b.sh is exported where it is defined; no fixed check prefix in their print lines (#285)', () => {
  for (const [name, t] of [['long-echo-lib.sh', lib], ['long-echo-b.sh', bSh]] as const) {
    const bare = t.split('\n').filter((l) => /^ {2}[A-Za-z_][A-Za-z_0-9]*=/u.test(l));
    assert.deepEqual(bare, [], `${name}: a top-level figure defined without export`);
    // A printing line names its check by $check, never a fixed one (put_tap printed long-echo's in either check).
    assert.deepEqual(t.split('\n').filter((l) => l.includes('"live-check: long-echo:')), [], name);
  }
  assert.match(lib, /EVERY FIGURE at the top of this file and of long-echo-b\.sh is EXPORTED WHERE IT IS DEFINED/u);
});


test('(5) the verdict line names the backend alone: no version command is run for it (ruling 285-29) (#285)', async () => {
  for (const b of ['codex', 'claude', 'pi', 'omp', 'dsh']) {
    // A stand-in that records being asked; the line must never ask it.
    const r = await stepB(`${b}() { echo asked >> "<D>/asked"; echo "9.9.9"; }\nverdict_line ${b} "x"\n[ ! -e "<D>/asked" ] || echo "version asked"`);
    assert.deepEqual(r.lines, [P(`${b}: x`)], `${b} ${r.err}`);
  }
});
