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
tmm() { ${cli.during ? `[ -e ${join(dir, 'during.done')} ] || { : > ${join(dir, 'during.done')}; node ${join(dir, 'during.js')}; };` : ''} local k m; k=$(($(cat ${join(dir, 'reads')}) + 1)); echo "$k" > ${join(dir, 'reads')}; ${plant(`$k = ${pl?.room ?? -1}`)} m=$(head -n1 ${join(dir, 'rooms')}); [ "$(wc -l < ${join(dir, 'rooms')})" -gt 1 ] && sed -i 1d ${join(dir, 'rooms')}; [ "$m" != fail ] || return 1; local me="{\\"name\\":\\"lecodex2\\",\\"state\\":\\"$m\\"}"; [ "$m" != absent ] || me='{"name":"lecodex20","state":"idle"}'; local panes="\\"panes\\":\\"ok\\","; case $m in inconclusive) panes="\\"panes\\":\\"failed\\"," ;; sessionabsent) panes="\\"panes\\":\\"absent\\"," ;; nopanes) panes="" ;; esac; case $m in inconclusive|sessionabsent|nopanes) me='{"name":"lecodex2","state":"idle"}' ;; esac; echo "{$panes\\"agents\\":[${Object.entries(cli.others ?? {}).map(([n, st]) => `{\\"name\\":\\"${n}\\",\\"state\\":\\"${st}\\"},`).join('')}$me]}"; }; codex() { echo "codex-cli 0.166.0"; }
tmux() { local m; m=$(head -n1 ${join(dir, 'modes')}); [ "$(wc -l < ${join(dir, 'modes')})" -gt 1 ] && sed -i 1d ${join(dir, 'modes')}; [ "$m" != fail ] || return 1; echo "lecodex2 $m"; }
${shell.replaceAll('/work/le/', `${le}/`)}
tool_cell codex lecodex2 %7 1500 ${road}
${extra ? `snap() { find ${le} -path '*.tap/*' -type f -print0 | sort -z | xargs -0r cksum; }
cp "$cells" ${join(le, 'first')}; first=$(snap)
extra_enter codex lecodex2 %7 1500 ${road}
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
    // Ruling 285-19 (2), note 389: the product's prompt row of the line in ANOTHER session's window of the same name is
    // not this cell's: not measured by the same name as no row at all. Mutant: a reader by the window name alone.
    const { lines, err } = await drive({ echoAt: 1, otherSession: true }, 'paste');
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
    assert.deepEqual(lines.slice(0, 1), [`live-check: long-echo: codex (codex-cli 0.166.0): not-measured ${want} in its 1500 ${road} line`], `${JSON.stringify(cli)} ${err}`);
  }
  {
    // A refusal in its asked road's own steps is the product's: 'refused S of T'.
    const { lines, err } = await drive({ stub: { line: 'refused 2 of 3', code: 1, plan: '2' } }, 'keys');
    assert.deepEqual(lines.slice(0, 1), ['live-check: long-echo: codex (codex-cli 0.166.0): not-measured refused 2 of 3 in its 1500 keys line'], err);
  }
});

// (3) THE EXTRA ENTER (ruling 285-6 (1) as amended, (f), (g); ruling 285-15 with notes 288 and 290), after the first
// attempt's line is printed. The row's clock: the first attempt's window ends at 3, the quiet one at 6 (Q is its LAST
// successful no-prompt poll), the second window is counted from the extra Enter's reply. Every lane asserts the TOOL'S
// own line, the keys the stand-in was asked (zero or one more Enter), and that the first attempt's record (its
// cells'-file line and its tap's copy) is byte-equal after the diagnostic ('sealed yes'). The mutant each lane fails on
// is named beside it.
test('(3) the extra Enter: eligibility said positively, the three reads right before one key, three outcomes after its RPC, the sight judged after the product\'s row; the first attempt sealed (#285)', async () => {
  const first = "live-check: long-echo: timed out after 3s: lecodex2's 1500 paste line in the tap";
  const quiet = "live-check: long-echo: timed out after 3s: lecodex2's 1500 paste line, no key";
  const second = "live-check: long-echo: timed out after 3s: lecodex2's 1500 paste line after the extra Enter";
  const none = line(paste, 'the tap holds no prompt', 0);
  const head = 'live-check: long-echo: codex 1500 paste: ';
  const q = 'no prompt of the line in the tap 6 s since the first typing reply';
  const one = (cli: Cli) => drive(cli, 'paste', true);
  {
    // The CLI submits only at the extra Enter: the receipt, Q, the read that saw it, the judge's word after the row.
    const { lines, asked, err } = await one({ echoAt: 2 });
    assert.deepEqual(lines, [first, none, quiet, `${head}extra Enter: receipt read; ${q}; first seen 0 s since the extra Enter reply: whole`, 'sealed yes', `file cell codex the tap holds no prompt; ${tail}; ${agrees(0)}|enter codex 01 receipt|`], err);
    assert.deepEqual(asked, ['paste_text', 'key Enter', 'key Enter'], 'one extra Enter, nothing else');
  }
  // [the CLI, the diagnostic's line, the requests the stand-in saw, the cells'-file word, the lines before it]
  const extra = ['paste_text', 'key Enter', 'key Enter'];
  const no = ['paste_text', 'key Enter'];
  for (const [cli, said, ask, word, before] of [
    // Not arrived: said only because the second window's wait ran to its deadline. Mutant: the word on any non-sight.
    [{}, `extra Enter: receipt read; ${q}; no prompt of the line arrived within T`, extra, 'receipt', [first, none, quiet, second]],
    // ANOTHER prompt in the quiet window (a person's): no prompt OF THE LINE, said so, and the key (validator's HOLD at
    // 612ce92f). Mutant: 'nothing in the tap'.
    [{ plant: { at: 5, other: true } }, `extra Enter: receipt read; ${q}; other prompts in the tap 1; no prompt of the line arrived within T; other prompts in the tap 1`, extra, 'receipt', [first, none, quiet, second]],
    // The Enter's answer is an empty result: attempted, its outcome not measured, never a refusal.
    [{ door: { 3: 'empty' } }, `extra Enter attempted; its outcome not measured: no recognised reply to step 1 of 1; ${q}`, extra, 'unmeasured', [first, none, quiet]],
    // The product's REFUSAL of the Enter (its error envelope): one request counted, its outcome not measured.
    [{ door: { 3: false } }, `extra Enter attempted; its outcome not measured: refused 1 of 1; ${q}`, extra, 'unmeasured', [first, none, quiet]],
    // A sight after the Enter with no product row: said by name, no judge's word. Mutant: the verdict asked at once.
    [{ echoAt: 2, noRow: true }, `extra Enter: receipt read; ${q}; first seen 0 s since the extra Enter reply: the product recorded no prompt of the line`, extra, 'receipt',
      [first, none, quiet, "live-check: long-echo: timed out after 3s: lecodex2's prompt row of the line after the sight in the enter window"]],
    // The verdict's not-measured words pass through as what they are. Mutant: one word ('the tap could not be read') for all.
    [{ echoAt: 2, ghost: true }, `extra Enter: receipt read; ${q}; first seen 0 s since the extra Enter reply: not judged: witness: a prompt row the tap does not hold, of 2 rows and 1 tapped prompts`, extra, 'receipt', [first, none, quiet]],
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
    [{ refuse: true }, 'no extra Enter: the first attempt was not measured: refused 1 of 2 in its 1500 paste line', ['paste_text'], 'none', []],
    [{ plant: { at: 1, junk: true } }, 'no extra Enter: the first attempt was not measured: the tap could not be read after its 1500 paste line', no, 'none', []],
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
    const shell = ['ok', 'again', 'say', 'not_measured', 'verdict_line'].map((n) => fn(lib, n)).join('\n')
      + '\n' + ['entry_age', 'budget_init', 'left', 'bound_secs', 'plan_cell', 'plan_skip', 'run_cell', 'close_run'].map((n) => fn(ends, n)).join('\n');
    const figures = ['first_secs', 'type_secs', 'turn_secs', 'enter_secs', 'reserve_secs', 'kill_secs', 'remove_secs', 'extra_secs'].map((v) => (new RegExp(`^  ${v}=\\d+`, 'mu').exec(ends) ?? [''])[0].trim()).join('; ');
    const script = `set -euo pipefail
cells=${le}/cells; : > "$cells"; cfg=${dir}; session=s1; tap=${dir}; helper=${dir}; again_store=0; again_room=0; pace_secs=300; ${figures}
codex() { echo "codex-cli 0.166.0"; }
${shell.replaceAll('/work/le/', `${le}/`)}
echo $((${age} * 1000)) > ${join(dir, 'age')}; entry_age() { cat ${join(dir, 'age')}; }; age() { echo $(($(cat ${join(dir, 'age')}) + $1 * 1000)) > ${join(dir, 'age')}; }
${body}
node ${join(le, 'long-echo.mjs')} close "$cells" || echo "close exit $?"`;
    // An outer bound of the row's own, so a cell runner without its timeout turns the row RED instead of hanging it.
    const r = await run('timeout', [String(outer), 'bash', '-c', script], lifetime === null ? {} : { TMM_LIVE_LIFETIME_S: lifetime });
    return { lines: r.out.trim().split('\n'), err: r.err };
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
    const { lines, err } = await ledger(`budget_init\nplan_skip "kiro: its real CLI needs the owner's key"\nplan_cell codex 8192 one paste no\nplan_cell codex 8192 one paste yes\n${standIn}\nrun_cell 1 cell prefix\nrun_cell 2 cell whole none`);
    assert.deepEqual(lines.slice(1), [
      P("ledger: skipped by design: kiro: its real CLI needs the owner's key"), P('ledger: planned 1: codex 8192 one paste'), P('ledger: planned 2: codex 8192 one paste, flagged for the extra Enter'),
      'PASS: planned 2, not started by the budget 0, first-attempt records 2 (measured 2, not measured 0), skipped by design 1, extra Enter decision lines 1; the bound: per backend the first-attempt records equal the planned cells; not checked: their order, duplicate ledger claims, a flagged cell\'s decision',
    ], err);
    assert.match(lines[0], /^live-check: long-echo: the budget: lifetime 2700 s from the container's start; 40 s gone when the check began; /u);
  }
  // THE BOUND both ways, per backend (ruling 285-24 (A)); an unparseable line; an EMPTY line at validator's three places
  // (inside a frame, before it, after its end). Mutants: the bound unchecked; empty lines filtered before the forms.
  const one = 'plan_cell codex 1500 one paste no';
  for (const [body, why] of [
    [`${one}\nrun_cell 1 cell twice`, 'the bound: codex has 2 first-attempt records for 1 planned cells'],
    [`${one}\nplan_cell claude 1500 one paste no\nrun_cell 1 cell whole`, 'the bound: claude has 0 first-attempt records for 1 planned cells'],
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
    const { lines } = await ledger(`budget_init\n${standIn}\nplan_cell codex 1500 one paste no\nodd() { echo "cell codex whole; x" >> "$cells"; exit 124; }\nrun_cell 1 odd`);
    const flg = (new RegExp('^  first_secs=(\\d+)', 'mu').exec(ends) ?? [])[1];
    assert.ok(lines.some((l) => /^live-check: long-echo: codex: cell 1 ended with 124; its limit \d+ s$/u.test(l)) && !lines.some((l) => /ran out|limit ended/u.test(l)), `${lines.join('\n')} ${flg}`);
  }
  {
    // A write into a cell's own file after its frame was closed is named by the run's close.
    const { lines } = await ledger(`budget_init\n${standIn}\nplan_cell codex 1500 one paste no\nrun_cell 1 cell whole\necho "cell codex whole; x" >> "$cells.1"\nclose_run || echo "close_run exit $?"`);
    assert.ok(lines.some((l) => l.startsWith('FAIL: ') && l.includes('cell 1 wrote records after its frame was closed')) && lines.includes('close_run exit 1'), lines.join('\n'));
  }
  {
    // A not-measured cell fails the close; a name not given to the child ends it (no first record: the bound says so).
    const lost = await ledger(`budget_init\n${standIn}\nplan_cell codex 1500 one paste no\nrun_cell 1 cell lost`);
    assert.ok(closeOf(lost.lines).startsWith('FAIL: planned 1, not started by the budget 0, first-attempt records 1 (measured 0, not measured 1)'), lost.lines.join('\n'));
    const unset = await ledger(`budget_init\nplan_cell codex 1500 one paste no\nodd() { echo "$not_given" > /dev/null; echo "cell codex whole; x" >> "$cells"; }\nrun_cell 1 odd`);
    assert.ok(closeOf(unset.lines).includes('the bound: codex has 0 first-attempt records for 1 planned cells') && closeOf(unset.lines).includes('cell 1 ended with exit 1'), unset.lines.join('\n'));
  }
});

test('(4) the budget: the runner\'s lifetime read once, the container\'s one clock read at every admission, a cell started only when its enforced bound fits (#285)', async () => {
  const fig = (v: string) => Number((new RegExp(`^  ${v}=(\\d+)`, 'mu').exec(ends) ?? [])[1]);
  const after = Math.max(fig('first_secs') + fig('turn_secs'), 300);
  const tool = fig('type_secs') + fig('first_secs') + after + fig('extra_secs');
  const flagged = tool + 2 * fig('enter_secs') + fig('type_secs') + fig('first_secs');
  const fixed = fig('kill_secs') + fig('remove_secs') + fig('reserve_secs');
  {
    const { lines } = await ledger('bound_secs paste no; bound_secs keys yes; bound_secs product no || echo "no bound"');
    assert.deepEqual(lines.slice(0, 3), [String(tool), String(flagged), 'no bound']);
  }
  for (const life of [null, 'x', '0', String(fig('reserve_secs'))]) {
    const { lines } = await ledger(`budget_init || { echo "nothing starts"; exit 0; }\necho started`, life);
    assert.deepEqual(lines, ['live-check: long-echo: FAIL (the lifetime could not be read)', 'nothing starts'], String(life));
  }
  // EXACT equality fits; one second later the flagged cell does not, by name with what it NEEDS; the next, smaller one
  // still starts. The container was 40 s old; the row ages it T s after the first cell.
  const life = 2700; const t = life - 40 - (flagged + fixed);
  for (const [take, want] of [[t, 'PASS: planned 3, not started by the budget 0,'], [t + 1, 'FAIL: planned 3, not started by the budget 1,']] as [number, string][]) {
    const { lines, err } = await ledger(`budget_init\n${standIn}\nplan_cell codex 8192 one paste no\nplan_cell codex 8192 one paste yes\nplan_cell codex 8192 one paste no\nrun_cell 1 cell whole\nage ${take}\nrun_cell 2 cell whole none\nrun_cell 3 cell whole`, String(life));
    assert.ok(closeOf(lines).startsWith(want), `${lines.join('\n')} ${err}`);
    if (take === t + 1) assert.ok(lines.includes(P(`codex (codex-cli 0.166.0): not-measured not started: it needs ${flagged + fixed} s (its bound ${flagged} s, ${fig('kill_secs')} s of grace, ${fig('remove_secs')} s for its agent's removal, ${fig('reserve_secs')} s kept back) and ${life - 40 - take} s are left of the lifetime`)), lines.join('\n'));
  }
  {
    // The clock cannot step: SECONDS set back after aging the container gives nothing back. Mutant: SECONDS in left().
    const { lines } = await ledger(`budget_init\n${standIn}\nplan_cell codex 8192 one paste yes\nage ${t + 1}\nSECONDS=0\nrun_cell 1 cell whole none`, String(life));
    assert.ok(closeOf(lines).startsWith('FAIL: planned 1, not started by the budget 1,'), lines.join('\n'));
  }
  {
    // The bound is ENFORCED: a cell that never ends is ended at its bound (the row's real second; the figures made small),
    // and the line says its code and its limit, nothing about what ended it. Mutant: no timeout (RED in the outer bound).
    const { lines, err } = await ledger(`budget_init\nfirst_secs=0; type_secs=0; turn_secs=0; pace_secs=0; enter_secs=0; extra_secs=1\nplan_cell codex 1500 one paste no\nhang() { node -e 'setInterval(() => {}, 1000)'; }\nrun_cell 1 hang`);
    assert.ok(lines.includes(P('codex: cell 1 ended with 124; its limit 1 s')), `${lines.join('\n')} ${err}`);
    assert.ok(closeOf(lines).includes('the bound: codex has 0 first-attempt records for 1 planned cells') && closeOf(lines).includes('cell 1 ended with exit 124'), lines.join('\n'));
  }
  {
    // A road with no declared bound never starts.
    const { lines } = await ledger(`budget_init\nplan_cell codex 1500 one product no\nhalf() { :; }\nrun_cell 1 half`);
    assert.ok(lines.includes(P('codex (codex-cli 0.166.0): not-measured not started: no bound is declared for its road product')), lines.join('\n'));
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
// expected values are those the body printed BEFORE the refactor (main 03a2f029), byte-equal there and after on all
// eleven lanes; a failing command with no handler (the body's generator, the control line's file) still ends the check.
const STAND = [
  "unset SECONDS; SECONDS=0",
  "sleep() { SECONDS=$((SECONDS + 400)); }",
  "# q <name> <default>: the next answer of a queue (the last one repeats).",
  "q() { local f=\"$SD/$1\" l; if [ -s \"$f\" ]; then l=$(head -1 \"$f\"); if [ \"$(wc -l < \"$f\")\" -gt 1 ]; then sed -i 1d \"$f\"; fi; else l=$2; fi; printf '%s' \"$l\"; }",
  "ans() { local a; a=$(q \"$1\" \"$2\"); A_OUT=@{a#* }; [ \"$A_OUT\" != \"$a\" ] || A_OUT=\"\"; return \"@{a%% *}\"; }",
  "tmm() { case $1 in registry) return 0 ;; spawn) ans spawn 0; return $? ;; agent) echo \"remove $3\" >> \"$SD/log\"; return 0 ;; *) echo \"unexpected tmm $*\" >> \"$SD/log\"; return 9 ;; esac; }",
  "agent_ready() { ans ready 0; }",
  "put_tap() { echo \"put_tap\" >> \"$SD/log\"; ans put_tap 0; }",
  "tapped() { ans tapped 0; }",
  "live_session() { ans session \"0 s1\" || return $?; printf '%s' \"$A_OUT\"; }",
  "point() { ans point \"0 5\" || return $?; printf '%s' \"$A_OUT\"; }",
  "post() { echo \"post $1 $(head -c 40 \"$2\")\" >> \"$SD/log\"; ans post 0 || return $?; MSG=m1; }",
  "outcome_of() { ans outcome \"0 receipt\"; local r=$?; LAST=$A_OUT; return $r; }",
  "pace() { ans pace 0; }",
  "pane_note() { echo \"pane_note $*\" >> \"$SD/log\"; }",
  "screen_class() { echo no-echo; }",
  "for c in codex claude pi omp dsh; do eval \"$c() { echo '$c 9.9.9'; }\"; done",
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
    ['codex did-not-start', 'claude the room could not be read', 'pi the store could not be read before its 1500 one line', "omp the live project's session could not be read", 'dsh no-tap']],
  control2: [{ post: ['2', '1', '0'], outcome: ['0 report', '1 none', '2 ', '0 receipt'], verdict: [W] }, 1, 'dsh 7', 'codex claude pi omp dsh',
    ['codex the body could not be read, so nothing was posted for its control line', 'claude the post answered no id for its control line', 'pi the control line was reported, with no receipt', 'omp the store could not be read']],
  control3: [{ pace: ['1', '2', '0'], count: ['0 0', '1 ', '0 1'], verdict: [W] }, 1, 'dsh 7', 'codex claude pi omp dsh', ['codex not-idle', 'claude the room could not be read', 'pi no-tap', 'omp the tap could not be read']],
  body_fails: [{ body: ['0', '0', '1', '0'], verdict: [W] }, 1, 'codex 2', '', []],
  outcomes: [{ outcome: ['0 receipt', '1 pending', '1 pending', '0 receipt', '1 none', '1 none', '0 receipt', '2 ', '2 ', '0 report', '0 receipt'], verdict: [W] }, 1, 'dsh 7', 'codex claude pi omp dsh',
    ['codex a pending row and no outcome after its 1500 one line', 'claude no fact of the message in the store after its 1500 one line', 'pi the store could not be read after its 1500 one line', 'omp the control line was reported, with no receipt']],
  taps: [{ tapped: '1 0 1 0 0 0 0 0'.split(' '), verdict: [W] }, 1, 'pi 7, omp 7, dsh 7', 'codex claude pi omp dsh', ['codex no-tap before its 1500 one line', 'claude no-tap after its 1500 one line']],
  length_fails: [{ length: ['0', '1', '0'], verdict: [W] }, 1, 'codex 6, claude 7, pi 7, omp 7, dsh 7', 'codex claude pi omp dsh', ['codex the body could not be read in its 1500 many line']],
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
      if (lane !== 'body_fails' && lane !== 'ctl_blocked') assert.match(r.out.trimEnd().split('\n').at(-1) ?? '', status === 0 ? /^live-check: long-echo: PASS: / : /^live-check: long-echo: FAIL: /u);
    } finally { rmSync(d, { recursive: true, force: true }); }
  }
});
