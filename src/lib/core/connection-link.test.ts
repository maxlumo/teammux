import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { buildConnectionLink, carriesCredentialKey, endpointOf, isBulkInsert, parseConnectionLink, routeOfHash, type ConnectionLink } from './connection-link.ts';

// Fixture credentials are fake. The link is a secret in real use; nothing in
// the module logs or throws on it.

const linkOf = (text: string): ConnectionLink => {
  const parsed = parseConnectionLink(text);
  assert.equal(parsed.kind, 'link', `a link: ${text.replace(/token=[^&]*/u, 'token=<token>')}`);
  return (parsed as { kind: 'link'; link: ConnectionLink }).link;
};
const kindOf = (text: string) => {
  const parsed = parseConnectionLink(text);
  return parsed.kind === 'unusable' ? `unusable:${parsed.reason}` : parsed.kind;
};

const TUPLES = [
  { address: 'ws://192.168.1.5:9899', token: 'tok', socket: '/tmp/tmux-1000/default' },
  { address: 'wss://mac.tail.ts.net/ws', token: 'tok', socket: '' },
  { address: 'ws://[::1]:19900', token: '', socket: '/local/sock' },
  { address: 'wss://host.example', token: 'fake-token&=+ %/?#', socket: '/tmp/fake socket' },
  { address: 'wss://host.example/a/b/', token: 'T', socket: '' },
  { address: 'ws://h:9899', token: '', socket: '' },
];

test('build then parse returns the same address, token and socket, an empty one included', () => {
  for (const t of TUPLES) {
    const built = buildConnectionLink(t)!;
    assert.ok(built, 'a link was built');
    assert.deepEqual(linkOf(built), { address: t.address, token: t.token, socket: t.socket }, built.replace(t.token, '<token>'));
  }
});

test('a seeded round trip: any token and socket of awkward characters over every endpoint shape comes back exactly (#175)', () => {
  let seed = 175;
  const next = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed; };
  const ALPHABET = ['a', 'Z', '0', ' ', '&', '=', '+', '%', '/', '?', '#', '~', ':', '@', '[', ']', '\u00e9', '\u4e2d', '\ud83d\ude00', ';', ',', '"', "'"];
  const text = () => Array.from({ length: next() % 24 }, () => ALPHABET[next() % ALPHABET.length]).join('');
  const ENDPOINTS = ['ws://h:9899', 'wss://h/ws', 'wss://h/p/ws', 'ws://[::1]:19900', 'wss://h/ws?region=eu&&x', 'wss://h/ws?', 'wss://h.example/a/b/', 'ws://10.0.0.1:1/x%20y/ws'];
  for (let i = 0; i < 2000; i++) {
    const tuple = { address: ENDPOINTS[i % ENDPOINTS.length]!, token: text(), socket: text() };
    assert.deepEqual(linkOf(buildConnectionLink(tuple)!), tuple, `case ${i}`);
  }
});

test('a built link is always recognisably a link: all three parameters are written, empty when there is nothing (#175)', () => {
  assert.equal(buildConnectionLink({ address: 'ws://h:9899', token: 'T', socket: '/s' }), 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899&token=T&socket=%2Fs');
  assert.equal(buildConnectionLink({ address: 'ws://h:9899', token: 'T' }), 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899&token=T&socket=');
  assert.equal(buildConnectionLink({ address: 'ws://h:9899', socket: '/s' }), 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899&token=&socket=%2Fs');
  assert.equal(buildConnectionLink({ address: 'ws://h:9899' }), 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899&token=&socket=', 'both empty is still a link');
});

test('a built link is the gateway\u2019s own web page: ws gives http, wss gives https, the page is the endpoint\u2019s directory, and nothing names the page the app runs from (#175)', () => {
  // Literals from the design note (board #175 note 2).
  const rows: [string, string][] = [
    ['ws://h:9899', 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899&token=T&socket='],
    ['ws://h:9899/ws', 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899%2Fws&token=T&socket='],
    ['wss://h/ws', 'https://h/#?addr=wss%3A%2F%2Fh%2Fws&token=T&socket='],
    ['wss://h/p/ws', 'https://h/p/#?addr=wss%3A%2F%2Fh%2Fp%2Fws&token=T&socket='],
    ['wss://h/ws?region=eu', 'https://h/#?addr=wss%3A%2F%2Fh%2Fws%3Fregion%3Deu&token=T&socket='],
    ['ws://h:9899?x=1', 'http://h:9899/#?addr=ws%3A%2F%2Fh%3A9899%3Fx%3D1&token=T&socket='],
    ['ws://[::1]:9899', 'http://[::1]:9899/#?addr=ws%3A%2F%2F%5B%3A%3A1%5D%3A9899&token=T&socket='],
    ['wss://host.example/a/b/', 'https://host.example/a/b/#?addr=wss%3A%2F%2Fhost.example%2Fa%2Fb%2F&token=T&socket='],
    ['WSS://h/p/socket', 'https://h/p/#?addr=wss%3A%2F%2Fh%2Fp%2Fsocket&token=T&socket='],
  ];
  for (const [address, want] of rows) assert.equal(buildConnectionLink({ address, token: 'T' }), want, address);
});

test('the page part is a browser-safe URL: a Unicode host goes to Punycode, a non-ASCII path and an escaped space stay percent-encoded, while addr keeps the address byte for byte (#175 validator note 20)', () => {
  // Punycode from Python's idna codec ('\u7f51\u5173' -> xn--d6q013i); UTF-8 bytes of '\u56e2\u961f' are E5 9B A2 E9 98 9F.
  const rows: [string, string][] = [
    ['wss://\u7f51\u5173.example.test/p/ws', 'https://xn--d6q013i.example.test/p/#?addr=wss%3A%2F%2F%E7%BD%91%E5%85%B3.example.test%2Fp%2Fws&token=T&socket='],
    ['wss://example.test/\u56e2\u961f/ws', 'https://example.test/%E5%9B%A2%E9%98%9F/#?addr=wss%3A%2F%2Fexample.test%2F%E5%9B%A2%E9%98%9F%2Fws&token=T&socket='],
    ['wss://example.test/a%20b/ws', 'https://example.test/a%20b/#?addr=wss%3A%2F%2Fexample.test%2Fa%2520b%2Fws&token=T&socket='],
  ];
  for (const [address, want] of rows) {
    assert.equal(buildConnectionLink({ address, token: 'T' }), want, address);
    assert.deepEqual(linkOf(want), { address, token: 'T', socket: '' }, `round trip: ${address}`);
  }
  assert.equal(buildConnectionLink({ address: 'wss://example.test/a b/ws', token: 'T' }), null, 'a raw space is no endpoint, as before');
  for (const t of TUPLES) assert.match(buildConnectionLink(t)!.split('#')[0]!, /^[\x21-\x7e]+$/u, 'the page part is printable ASCII');
});

test('a built link keeps every credential after the #, the part a browser never sends: the page URL has no query (#175)', () => {
  for (const t of TUPLES) {
    const built = buildConnectionLink(t)!;
    const hash = built.indexOf('#');
    assert.match(built, /^https?:\/\//u, 'an http(s) link');
    assert.ok(hash > 0, 'credentials after #');
    assert.equal(built.slice(0, hash).includes('?'), false, 'no query before the #');
    assert.equal(carriesCredentialKey(built.slice(0, hash)), false, 'no credential before the #');
    assert.equal(new URL(built).search, '', 'what a browser would send carries no query');
  }
});

test('parsing is by PRESENCE of the parameter, not truthiness: an empty value is a value that clears', () => {
  assert.deepEqual(linkOf('ws://h:9899?token=&socket='), { address: 'ws://h:9899', token: '', socket: '' });
  assert.deepEqual(linkOf('ws://h:9899?token='), { address: 'ws://h:9899', token: '', socket: null });
  assert.deepEqual(linkOf('ws://h:9899?socket='), { address: 'ws://h:9899', token: null, socket: '' });
  assert.deepEqual(linkOf('https://app.example/?addr=ws://h:1&token='), { address: 'ws://h:1', token: '', socket: null });
});

test('a hand-typed bare address is just an address', () => {
  for (const text of ['ws://h:9899', 'wss://h/ws', 'ws://h:9899/', 'h:9899', '192.168.1.5:9899', 'ws://h:9899?x=1', 'wss://h/ws?a=b']) {
    assert.equal(kindOf(text), 'none', text);
  }
});

test('the endpoint\u2019s own query survives byte for byte; the credentials come out of it', () => {
  const endpoint = 'wss://h/ws?a=b%20c&x=1/2&y';
  const built = buildConnectionLink({ address: endpoint, token: 'T', socket: '/s' })!;
  assert.equal(built, 'https://h/#?addr=wss%3A%2F%2Fh%2Fws%3Fa%3Db%2520c%26x%3D1%2F2%26y&token=T&socket=%2Fs', 'the endpoint query travels inside addr, encoded');
  assert.deepEqual(linkOf(built), { address: endpoint, token: 'T', socket: '/s' });
  assert.deepEqual(linkOf('wss://h/ws?x=1&token=T&y=2'), { address: 'wss://h/ws?x=1&y=2', token: 'T', socket: null });
});

test('an endpoint whose query already holds token or socket cannot carry a link: the builder refuses, the parser calls a repeated key unusable', () => {
  for (const address of ['wss://h/ws?token=route', 'wss://h/ws?x=1&socket=a', 'wss://h/ws?TOKEN=1&token=2', 'wss://h/ws#frag', '', '   ']) {
    assert.equal(buildConnectionLink({ address, token: 'AUTH', socket: '/s' }), null, JSON.stringify(address));
  }
  assert.equal(kindOf('wss://h/ws?token=route&token=AUTH'), 'unusable:ambiguous');
  assert.equal(kindOf('wss://h/ws?socket=a&token=T&socket=b'), 'unusable:ambiguous');
  assert.equal(kindOf('https://front.example/?addr=ws://h:1&token=A&token=B'), 'unusable:ambiguous', 'the old form too: the first token is never taken silently');
  assert.equal(kindOf('https://front.example/#/x?addr=ws://h:1&socket=a&socket=b'), 'unusable:ambiguous');
  assert.equal(kindOf('https://app.example/?addr=wss://h/ws?token=route&token=AUTH'), 'unusable:address-credential');
  assert.equal(kindOf('https://app.example/?addr=wss%3A%2F%2Fh%2Fws%3Ftoken%3Droute&token=AUTH'), 'unusable:address-credential', 'a credential key inside the endpoint itself');
});

test('new form: a trailing slash after the host is dropped, the hash is ignored, the scheme is lower case', () => {
  assert.deepEqual(linkOf('ws://h:9899/?token=T'), { address: 'ws://h:9899', token: 'T', socket: null });
  assert.deepEqual(linkOf('wss://h/ws/?token=T'), { address: 'wss://h/ws/', token: 'T', socket: null });
  assert.deepEqual(linkOf('ws://h:9899?socket=%2Ftmp%2Fs#frag'), { address: 'ws://h:9899', token: null, socket: '/tmp/s' });
  assert.deepEqual(linkOf('  WSS://h/ws?token=T\n'), { address: 'wss://h/ws', token: 'T', socket: null });
});

test('old form: the front end is ignored; addr, address and server all name the gateway; the hash form is read', () => {
  const want = { address: 'ws://h:9899', token: 'T', socket: '/s' };
  assert.deepEqual(linkOf('https://app.example/x/?addr=ws%3A%2F%2Fh%3A9899&token=T&socket=%2Fs'), want);
  assert.deepEqual(linkOf('http://localhost:5173/?address=ws://h:9899&token=T&socket=/s'), want);
  assert.deepEqual(linkOf('http://192.168.1.2:9899/?server=ws://h:9899&token=T&socket=/s'), want);
  assert.deepEqual(linkOf('https://app.example/#/page?addr=ws://h:9899&token=T&socket=/s'), want);
  assert.deepEqual(linkOf('tauri://localhost/?addr=ws://h:9899&token=T&socket=/s'), want, 'any front-end scheme');
});

test('old form: an address with no scheme is read with the link\u2019s own, a lone slash is dropped', () => {
  assert.equal(linkOf('https://app.example/?addr=h:9899&token=T').address, 'wss://h:9899');
  assert.equal(linkOf('http://app.example/?addr=h:9899&token=T').address, 'ws://h:9899');
  assert.equal(linkOf('https://app.example/?addr=wss://h/&token=T').address, 'wss://h');
  assert.deepEqual(linkOf('https://app.example/?addr=ws://h:1'), { address: 'ws://h:1', token: null, socket: null });
});

test('the old token-only link names no server: recognised, and unusable, in the query and in the hash', () => {
  for (const text of [
    'https://app.example/?token=T', 'https://app.example/?token=T&socket=/s', 'https://app.example/?socket=/s',
    'https://app.example/#/files?token=T', 'tauri://localhost/?token=',
  ]) assert.equal(kindOf(text), 'unusable:no-address', text);
});

test('a link that names no usable host is unusable, not a half-filled address', () => {
  for (const text of ['ws://?token=T', 'wss:///?token=T', 'ws://%ZZ?token=T', 'wss://?socket=%2Fs',
    'https://app.example/?addr=wss://%ZZ&token=T', 'https://app.example/?addr=ws://&token=T']) {
    assert.equal(kindOf(text), 'unusable:no-address', text);
  }
  assert.equal(kindOf('ws://[::1]:19900?token=T'), 'link', 'an IPv6 host is a host');
});

test('what is not a link is left alone: text, a web page without credentials, a malformed URL', () => {
  for (const text of [
    '', '   ', 'https://app.example/', 'https://app.example/?page=files', 'http://', 'plain words', 'my-token-is-here', 'mytoken=1',
  ]) assert.equal(kindOf(text), 'none', JSON.stringify(text));
});

test('any other text that carries a credential parameter is unusable too, so it is never left in view', () => {
  for (const text of [
    'host:9899?token=x', 'connect to ws://h:9899?token=T please', 'not a url ?token=T', 'ws://h:9899?token=a b',
    'token=T', '?token=T', '&socket=%2Fs', 'ws://h:9899 token=T', 'https://app.example/?token=', 'https://app.example/?addr=&token=T',
  ]) assert.equal(kindOf(text), 'unusable:no-address', text);
});

test('a text is split only where it arrives whole: a paste, a drop, a clipboard suggestion, never one typed character', () => {
  for (const inputType of ['insertFromPaste', 'insertFromDrop', 'insertFromYank', 'insertReplacementText']) assert.equal(isBulkInsert({ inputType }), true, inputType);
  assert.equal(isBulkInsert({ inputType: 'insertText', data: 'wss://h/ws?token=T' }), true, 'a keyboard committing a clipboard chip');
  assert.equal(isBulkInsert({ inputType: 'insertText', data: 'A' }), false, 'one typed character');
  assert.equal(isBulkInsert({ inputType: 'insertCompositionText', data: 'abc' }), false, 'an IME composition');
  assert.equal(isBulkInsert({ inputType: 'deleteContentBackward' }), false);
  assert.equal(isBulkInsert({}), false, 'an event that says nothing is not a paste');
});

test('ONE reading of a credential key: a hash, an encoded key or another case never turns credential text into plain text', () => {
  for (const text of [
    'ws://h/ws#?token=SECRET', 'ws://h/ws?x=1#token=SECRET', 'https://front.example/#token=SECRET', 'https://front.example/#/files?socket=%2Fs',
    'text ?%74oken=SECRET', 'text &%53OCKET=%2Fs', 'ws://h/ws#?TOKEN=SECRET', 'a=b token=SECRET',
  ]) assert.equal(kindOf(text), 'unusable:no-address', text);
  // The same key reading inside a real link.
  assert.deepEqual(linkOf('wss://h/ws?%74oken=T&SOCKET=%2Fs'), { address: 'wss://h/ws', token: 'T', socket: '/s' });
  assert.equal(buildConnectionLink({ address: 'wss://h/ws?%74oken=route', token: 'AUTH' }), null, 'an encoded credential key in the endpoint collides too');
  assert.equal(kindOf('wss://h/ws?%74oken=route&token=AUTH'), 'unusable:ambiguous');
  // A hash that carries nothing is ignored, and one beside a link does not stop it.
  assert.deepEqual(linkOf('ws://h:9899?token=T#frag'), { address: 'ws://h:9899', token: 'T', socket: null });
  assert.deepEqual(linkOf('ws://h:9899?token=T#token=Z'), { address: 'ws://h:9899', token: 'T', socket: null }, 'the hash is dropped, not read');
  // Anything the parser calls none is credential-free by the same reading.
  for (const text of ['ws://h:9899', 'wss://h/ws?x=1', 'plain words', 'https://front.example/#/files', 'a=b c=d', 'mytoken=1', 'token', '?tokens=1']) {
    assert.equal(kindOf(text), 'none', text);
    assert.equal(carriesCredentialKey(text), false, text);
  }
});

test('the endpoint query survives byte for byte: empty segments and a lone ? included', () => {
  for (const endpoint of ['wss://h/ws?a=1&&b=2&', 'wss://h/ws?', 'wss://h/ws?&', 'wss://h/ws?a=1&', 'wss://h/ws?&a=1', 'wss://h/ws?a&b=%20', 'wss://h/ws?x=1&&']) {
    const built = buildConnectionLink({ address: endpoint, token: 'T', socket: '/s' })!;
    assert.ok(built, endpoint);
    assert.deepEqual(linkOf(built), { address: endpoint, token: 'T', socket: '/s' }, endpoint);
  }
  assert.deepEqual(linkOf('wss://h/ws?a=1&&token=T&&b=2'), { address: 'wss://h/ws?a=1&&&b=2', token: 'T', socket: null }, 'only the credential segment leaves; the separators around it stay');
});

test('the route kept after a link is taken from the address bar never carries a credential', () => {
  assert.equal(routeOfHash(''), '');
  assert.equal(routeOfHash('#/files'), '#/files');
  assert.equal(routeOfHash('#/files?addr=ws://h:1&token=T'), '#/files');
  assert.equal(routeOfHash('#token=T'), '');
  assert.equal(routeOfHash('#%74oken=T'), '');
  assert.equal(routeOfHash('#/a&socket=%2Fs'), '');
  assert.equal(routeOfHash('#?addr=ws%3A%2F%2Fh%3A1&token=T&socket='), '', 'a link with no route leaves no bare # behind (#175)');
  assert.equal(routeOfHash('#'), '');
});

test('a decoded old addr is an endpoint like any other: a fragment, a hidden credential or a foreign scheme makes the whole link unusable (a hidden credential has its own reason), and the outer token is never approval', () => {
  for (const key of ['addr', 'address', 'server']) {
    assert.equal(kindOf(`https://front.example/?${key}=wss%3A%2F%2Fh%2Fws%23token%3DSECRET-ONE&token=OUTER-TOKEN`), 'unusable:address-credential', `${key}: a credential in the fragment`);
    assert.equal(kindOf(`https://front.example/?${key}=wss%3A%2F%2Fh%2Fws%23socket%3D%252Fs&token=OUTER-TOKEN`), 'unusable:address-credential', `${key}: a socket in the fragment`);
    assert.equal(kindOf(`https://front.example/?${key}=wss%3A%2F%2Fh%2Fws%23frag&token=OUTER-TOKEN`), 'unusable:no-address', `${key}: an ordinary fragment is no WebSocket endpoint`);
    assert.equal(kindOf(`https://front.example/?${key}=wss%3A%2F%2Fh%2Fws%3F%2574oken%3DSECRET-ONE&token=OUTER-TOKEN`), 'unusable:address-credential', `${key}: an encoded key in the endpoint query`);
    assert.equal(kindOf(`https://front.example/?${key}=ws%3A%2F%2Fh%3A99999&token=OUTER-TOKEN`), 'unusable:no-address', `${key}: a bad port`);
    assert.equal(kindOf(`https://front.example/?${key}=http%3A%2F%2Fh%3A1&token=OUTER-TOKEN`), 'unusable:no-address', `${key}: an http address is no WebSocket gateway, and is not turned into wss://http://`);
    assert.equal(kindOf(`https://front.example/?${key}=ftp%3A%2F%2Fh&token=OUTER-TOKEN`), 'unusable:no-address', `${key}: nor is any other scheme`);
  }
});

test('the invariant: every link the parser accepts carries an address that endpointOf calls an endpoint, unchanged', () => {
  const accepted = [
    ...TUPLES.map((t) => buildConnectionLink(t)!),
    'wss://h/ws?token=T&socket=%2Fs', 'ws://h:9899/?token=T', '  WSS://h/ws?token=T\n', 'wss://h/ws?a=1&&b=2&token=T&&',
    'https://app.example/x/?addr=ws%3A%2F%2Fh%3A9899&token=T', 'http://localhost:5173/?address=ws://h:9899&token=T',
    'http://192.168.1.2:9899/?server=ws://h:9899&token=T', 'https://app.example/#/page?addr=ws://h:9899&token=T',
    'tauri://localhost/?addr=ws://h:9899&token=T', 'https://app.example/?addr=h:9899&token=T', 'https://app.example/?addr=wss://h/&token=',
    'https://app.example/?addr=wss%3A%2F%2Fh%2Fws%3Fa%3D1%26%26b&token=T',
  ];
  for (const text of accepted) {
    const link = linkOf(text);
    assert.deepEqual(endpointOf(link.address), { kind: 'endpoint', address: link.address }, link.address);
  }
});

test('URL user info is a credential: the gateway authenticates by token, so user:pass@ is never part of an endpoint (#405)', () => {
  for (const text of [
    'ws://user@h:9899', 'wss://user:SECRET-ONE@h/ws', 'ws://@h:9899', 'wss://u:p@[::1]:19900/ws', 'user:SECRET-ONE@h:9899', 'user@h', 'mailto:a@b',
    'wss://user:pw@h/ws?x=1',
  ]) {
    assert.deepEqual(endpointOf(text), { kind: 'credential' }, `endpointOf ${text.replace(/SECRET-ONE/u, '<secret>')}`);
    assert.equal(kindOf(text), 'unusable:address-credential', `parse ${text.replace(/SECRET-ONE/u, '<secret>')}`);
  }
  // Inside a link: the new form with a real query, and the old addr, after decoding.
  assert.equal(kindOf('wss://user:pw@h/ws?token=T&socket=%2Fs'), 'unusable:address-credential');
  assert.equal(kindOf('https://front.example/?addr=mailto%3Aa%40b&token=OUTER-TOKEN'), 'unusable:address-credential', 'mailto:a@b is not turned into wss://mailto:a@b');
  assert.equal(kindOf('https://front.example/?addr=wss%3A%2F%2Fu%3Apw%40h%2Fws&token=OUTER-TOKEN'), 'unusable:address-credential');
  assert.equal(kindOf('https://front.example/?address=u%40h%3A1&token=OUTER-TOKEN'), 'unusable:address-credential', 'a scheme-less user@host:port too');
  assert.equal(buildConnectionLink({ address: 'wss://user:pw@h/ws', token: 'T' }), null, 'and the builder refuses it');
  // Unchanged: a bare host or host:port, and an @ that is not user info.
  assert.deepEqual(endpointOf('wss://h/ws@x?y=a@b'), { kind: 'endpoint', address: 'wss://h/ws@x?y=a@b' }, 'an @ after the authority is not user info');
  assert.equal(kindOf('h:9899'), 'none');
  assert.equal(kindOf('192.168.1.5:9899'), 'none');
  assert.equal(kindOf('ws://h:9899'), 'none');
  assert.equal(kindOf('mail me at a@b.example'), 'none', 'free text with spaces is not judged as an address');
  assert.deepEqual(endpointOf('h:9899'), { kind: 'invalid' });
});

// One grammar (review of #405): the user-info check and the URL parser that
// approves an endpoint must not disagree. `new URL` skips surplus slashes after a
// special scheme and treats a backslash as a slash, and reads a username and a
// password out of what is left.
const DISGUISED = [
  'wss:////user:SECRET-ONE@h/ws', 'wss:///user:SECRET-ONE@h/ws', 'ws://////user:SECRET-ONE@h:9899', '//user:SECRET-ONE@h/ws',
  'wss:\\\\user:SECRET-ONE@h/ws', 'wss:/\\user:SECRET-ONE@h/ws', 'wss://\\user:SECRET-ONE@h/ws', 'wss:\\/user:SECRET-ONE@h/ws', 'WSS:////USER:SECRET-ONE@h/ws',
  // The URL parser deletes tabs and newlines anywhere and percent-encodes a space in user info.
  'ws:\t//user:SECRET-ONE@h', 'ws:\n//user:SECRET-ONE@h', 'w\ts://user:SECRET-ONE@h', 'ws://\tuser:SECRET-ONE@h', 'ws:// user:SECRET-ONE@h',
  // Percent-encoded user and password, and a scheme-less one: refused for the @, whatever is in front of it.
  '%75ser:SECRET-ONE@h', 'u%40x:SECRET-ONE@h', 'ws:\\\\user:SECRET-ONE@h',
];

test('disguised user info is still user info: extra slashes, scheme-relative and backslash forms, direct, inside a link, inside a decoded old addr, and in the builder (#405)', () => {
  for (const text of DISGUISED) {
    const shown = text.replace(/SECRET-ONE/u, '<secret>');
    assert.deepEqual(endpointOf(text), { kind: 'credential' }, `endpointOf ${shown}`);
    assert.equal(kindOf(text), refusedKind(text), `parse ${shown}`);
    assert.ok(kindOf(`${text}?token=OUTER-TOKEN`).startsWith('unusable'), `inside a new link ${shown}`);
    assert.ok(kindOf(`https://front.example/?addr=${encodeURIComponent(text)}&token=OUTER-TOKEN`).startsWith('unusable:'), `inside a decoded old addr ${shown}`);
    assert.equal(buildConnectionLink({ address: text, token: 'T' }), null, `the builder ${shown}`);
  }
});

test('a successful endpoint implies its parsed URL has no username and no password, whatever slashes, backslashes and @ are thrown at it', () => {
  const schemes = ['ws:', 'wss:', 'WS:', 'http:', ''];
  const slashes = ['//', '///', '////', '\\', '/\\', '\\/', ''];
  const authorities = ['h', 'h:9899', 'user@h', 'user:pw@h:1', '@h', 'u:@h', ':p@h', '[::1]:19900', 'a.b.c'];
  const tails = ['', '/', '/ws', '/ws@x', '?y=a@b', '/p?q=@'];
  let endpoints = 0;
  for (const scheme of schemes) for (const slash of slashes) for (const authority of authorities) for (const tail of tails) {
    const result = endpointOf(`${scheme}${slash}${authority}${tail}`);
    if (result.kind !== 'endpoint') continue;
    endpoints++;
    const url = new URL(result.address);
    assert.equal(url.username + url.password, '', `no user info in ${result.address}`);
    assert.match(result.address, /^wss?:\/\/[^/\\]/u, 'and the canonical shape: scheme://host');
  }
  assert.ok(endpoints > 20, `the sweep did accept real endpoints (${endpoints})`);
});

test('whatever the parser deletes or reads around a start of ws, wss, http or https, text it calls none carries no user info (#405 sweep)', () => {
  const gaps = ['', '\t', '\n', ' ', '\t\t'];
  let parsed = 0;
  for (const scheme of ['ws:', 'wss:', 'WSS:', 'http:']) for (const a of gaps) for (const slash of ['//', '///', '\\\\', '/\\', '']) for (const b of gaps) for (const authority of ['h', 'user@h', 'user:pw@h', '@h', 'u:@h']) {
    const text = `${scheme}${a}${slash}${b}${authority}/ws`;
    if (kindOf(text) !== 'none') continue;
    let url: URL;
    try { url = new URL(text); } catch { continue; }
    parsed++;
    assert.equal(url.username + url.password, '', `user info hidden in ${JSON.stringify(text)}`);
  }
  assert.ok(parsed > 10, `the sweep did parse clean text (${parsed})`);
});

// Characters that hide a credential from a reading that starts at the scheme: the C0 controls,
// and the ones the URL parser itself does NOT strip (DEL, NEL, the soft hyphen, zero-width and
// direction marks, the word joiner), plus the whitespace String.trim already forgives at the ends.
const EXTRA = ['\u007f', '\u0085', '\u00ad', '\u200b', '\u200c', '\u200d', '\u200e', '\u2060', '\ufeff', '\u00a0', '\u3000'];
const HIDING = [...Array.from({ length: 33 }, (_, code) => String.fromCharCode(code)), ...EXTRA];
const hiddenIn = (text: string) => /[\p{Cc}\p{Cf}]/u.test(text.trim());
const refusedKind = (text: string) => (hiddenIn(text) ? 'unusable:hidden' : 'unusable:address-credential');

// The classifier and the standards URL parser must agree. This is the invariant, asserted over
// a grid rather than argued: for every fixture, if `new URL` reads a username or a password,
// the text is NOT classified as none, is not an endpoint, and is not a usable link. C0
// characters U+0000 to U+0020 are put around each (the parser trims them; String.trim does not).
const C0 = HIDING;
const AGREEMENT_BASES = [
  'wss://user:SECRET-ONE@h/ws', 'ws://user@h:9899', 'wss://:SECRET-ONE@h', 'wss:////user:SECRET-ONE@h/ws', 'wss:\\\\user:SECRET-ONE@h/ws',
  'WSS://user:SECRET-ONE@h/ws?token=OUTER-TOKEN', 'wss://user:SECRET-ONE@h/ws?token=OUTER-TOKEN&socket=%2Fs', 'http://user:SECRET-ONE@h/', 'ws:\t//user:SECRET-ONE@h',
  'https://front.example/?addr=wss%3A%2F%2Fuser%3ASECRET-ONE%40h%2Fws&token=OUTER-TOKEN',
  // controls: the same text with no user info, and the legitimate @ in a path or query
  'wss://h/ws', 'wss://h/ws@x?y=a@b', 'wss://h/ws?token=T', 'user:SECRET-ONE@h:9899', '//user:SECRET-ONE@h/ws', 'mailto:a@b', '@h:9899',
];

function agreementFixtures(): string[] {
  const out: string[] = [];
  for (const base of [...AGREEMENT_BASES, ...DISGUISED]) {
    out.push(base);
    for (const c of C0) out.push(`${c}${base}`, `${base}${c}`, `${c}${base}${c}`);
    out.push(`\u0001${base}\u001f`, ` ${base} `, `\u0001 ${base} \u001f`);
  }
  return out;
}

test('the classifier agrees with the standards URL parser: whenever new URL reads a username or password, the text is not none, not an endpoint, and not a usable link (#405 agreement)', () => {
  let withUserInfo = 0;
  let clean = 0;
  for (const text of agreementFixtures()) {
    const shown = JSON.stringify(text).replace(/SECRET-ONE/gu, '<secret>');
    let read = false;
    try { const url = new URL(text); read = url.username !== '' || url.password !== ''; } catch { /* not a URL */ }
    const parsed = parseConnectionLink(text);
    const endpoint = endpointOf(text);
    if (read) {
      withUserInfo++;
      assert.notEqual(parsed.kind, 'none', `new URL reads user info, so it is not none: ${shown}`);
      assert.notEqual(endpoint.kind, 'endpoint', `nor an endpoint: ${shown}`);
      assert.equal(buildConnectionLink({ address: text, token: 'T' }), null, `nor buildable: ${shown}`);
    } else clean++;
    if (parsed.kind === 'link') {
      const url = new URL(parsed.link.address);
      assert.equal(url.username + url.password, '', `a usable link carries no user info: ${shown}`);
    }
    if (endpoint.kind === 'endpoint') {
      const url = new URL(endpoint.address);
      assert.equal(url.username + url.password, '', `an endpoint carries no user info: ${shown}`);
    }
  }
  assert.ok(withUserInfo > 200 && clean > 200, `the grid covers both sides (${withUserInfo} with user info, ${clean} without)`);
});

test('a seeded fuzz of scheme, slash, backslash, space, percent and @ shapes: whenever new URL reads user info, the classifier does not call the text none or an endpoint (#405 agreement)', () => {
  const pieces = ['ws', 'wss', 'http', 'https', 'WS', ':', '/', '/', '\\', '@', 'u', 'p', 'h', '.', ' ', '%40', '%75', '?', '#', 'x=1', '[', ']', '::1', '9', '-', '\t'];
  const schemes = ['ws:', 'wss:', 'http:', 'https:', 'WSS:', 'ws'];
  const SEED = 12345;           // printed in every message, so a failure can be replayed
  let seed = SEED;
  const next = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
  let read = 0;
  for (let i = 0; i < 40_000; i++) {
    let text = schemes[Math.floor(next() * schemes.length)]!;
    for (let k = 2 + Math.floor(next() * 9); k > 0; k--) text += pieces[Math.floor(next() * pieces.length)];
    if (next() < 0.7) text = text.replace(/h/u, 'u:p@h');
    let url: URL | null = null;
    try { url = new URL(text.trim()); } catch { /* not a URL */ }
    if (!url || (url.username === '' && url.password === '')) continue;
    read++;
    assert.notEqual(parseConnectionLink(text).kind, 'none', `not none: ${JSON.stringify(text)} (seed ${SEED}, iteration ${i})`);
    assert.notEqual(endpointOf(text).kind, 'endpoint', `not an endpoint: ${JSON.stringify(text)} (seed ${SEED}, iteration ${i})`);
  }
  assert.ok(read > 2000, `the fuzz did produce texts the parser reads user info from (${read}, seed ${SEED})`);
});

// Text that reaches `endpointOf` without the door: a percent-encoded character inside a link's
// decoded `addr` is only a control or format character AFTER decoding, and a saved address or a
// boot link is never pasted. The reason is the endpoint's: user info is `credential` wherever
// the hidden character sits; an address that only holds one is `invalid`, and as a link's
// address it is refused as "no server address". Nothing of either is echoed.
test('hidden characters that skip the door: credential for user info, invalid for a clean address, and always refused', () => {
  const hidden = ['\u0001', '\u007f', '\u0085', '\u00ad', '\u200b', '\u200d', '\u2060'];
  for (const c of hidden) {
    const shown = JSON.stringify(c);
    for (const userinfo of [`wss://user:SECRET-ONE@h${c}.example/ws`, `wss://us${c}er:SECRET-ONE@h.example/ws`, `wss://user:SECRET-ONE@h.example/ws${c}`]) {
      assert.deepEqual(endpointOf(userinfo), { kind: 'credential' }, `endpointOf ${shown} inside user info`);
      assert.equal(kindOf(`https://front.example/?addr=${encodeURIComponent(userinfo)}&token=OUTER-TOKEN`), 'unusable:address-credential', `a decoded addr with user info and ${shown}`);
    }
    for (const clean of [`wss://h${c}.example/ws`, `wss://h.example/ws${c}`, `wss://h.example/w${c}s`]) {
      assert.deepEqual(endpointOf(clean), { kind: 'invalid' }, `endpointOf ${shown} in a clean address`);
      assert.equal(kindOf(`https://front.example/?addr=${encodeURIComponent(clean)}&token=OUTER-TOKEN`), 'unusable:no-address', `a decoded addr with ${shown}`);
    }
    // In front of the scheme the decoded addr is not a ws address at all (it is read as a scheme-less host and refused).
    assert.equal(kindOf(`https://front.example/?addr=${encodeURIComponent(`${c}wss://user:SECRET-ONE@h.example/ws`)}&token=OUTER-TOKEN`), 'unusable:no-address', `${shown} in front of a decoded addr`);
  }
});

test('an endpoint holds no hidden character anywhere: trailing and inside are refused as the leading one is', () => {
  for (const c of ['\u0001', '\u007f', '\u0085', '\u00ad', '\u200b', '\u200d', '\u2060']) {
    for (const text of [`wss://h.example/ws${c}`, `wss://h${c}.example/ws`, `wss://h.example/w${c}s`, `ws://h:9899${c}`]) {
      assert.deepEqual(endpointOf(text), { kind: 'invalid' }, JSON.stringify(text));
      assert.equal(kindOf(text), 'unusable:hidden', JSON.stringify(text));
    }
  }
});

test('every disguised user-info form is refused with any hiding character before, after, around or inside it: as hidden characters, or as a credential when only trimmed whitespace is there (#405)', () => {
  for (const base of [...DISGUISED, 'user:SECRET-ONE@h:9899']) for (const c of HIDING) {
    const inside = /\s/u.test(c) ? [] : [`${base.slice(0, 2)}${c}${base.slice(2)}`];   // a space inside is prose, not a hidden character
    for (const text of [`${c}${base}`, `${base}${c}`, `${c}${base}${c}`, ...inside]) {
      const shown = JSON.stringify(text).replace(/SECRET-ONE/gu, '<secret>');
      assert.equal(kindOf(text), refusedKind(text), `parse ${shown}`);
      assert.deepEqual(endpointOf(text), { kind: 'credential' }, `endpointOf ${shown}`);
    }
  }
});

test('the validator\u2019s measured list: one invisible character before ws://user:PW@h.example/ws is refused whole, whatever it is, and the whitespace trim already handles stays handled', () => {
  const leaks = ['\u0000', '\u0001', '\u0008', '\u000e', '\u001f', '\u007f', '\u0085', '\u00ad', '\u200b', '\u200c', '\u200d', '\u200e', '\u2060'];
  for (const c of leaks) {
    assert.equal(kindOf(`${c}ws://user:SECRET-ONE@h.example/ws`), 'unusable:hidden', JSON.stringify(c));
    assert.equal(kindOf(`ws://user:SECRET-ONE@h.example/ws${c}`), 'unusable:hidden', `after ${JSON.stringify(c)}`);
    assert.equal(kindOf(`${c}wss://h.example/ws`), 'unusable:hidden', `a clean address is refused too: ${JSON.stringify(c)}`);
    assert.deepEqual(endpointOf(`${c}wss://h.example/ws`), { kind: 'invalid' }, 'and is no endpoint');
  }
  for (const c of ['\t', '\n', '\u000b', '\u000c', '\r', ' ', '\u00a0', '\ufeff', '\u3000']) {
    assert.equal(kindOf(`${c}ws://user:SECRET-ONE@h.example/ws${c}`), 'unusable:address-credential', `trimmed: ${JSON.stringify(c)}`);
    assert.equal(kindOf(`${c}wss://h.example/ws?token=T${c}`), 'link', `a clean link with ${JSON.stringify(c)} around it is still a link`);
    assert.deepEqual(endpointOf(`${c}wss://h.example/ws${c}`), { kind: 'endpoint', address: 'wss://h.example/ws' });
  }
});

test('control characters around a text never make an endpoint: only the whitespace String.trim removes is forgiven', () => {
  for (const c of C0) {
    for (const base of ['wss://h/ws', 'ws://h:9899']) {
      const result = endpointOf(`${c}${base}${c}`);
      if (/\s/u.test(c)) assert.equal(result.kind, 'endpoint', `whitespace ${JSON.stringify(c)} is trimmed`);
      else assert.notEqual(result.kind, 'endpoint', `control ${JSON.stringify(c)} is not an endpoint`);
    }
  }
});

test('non-canonical syntax with no user info is not an endpoint either, and is not credential-bearing text', () => {
  for (const text of ['wss:////h/ws', 'wss://h\\ws', 'ws:\\\\h', 'wss:///h']) {
    assert.deepEqual(endpointOf(text), { kind: 'invalid' }, text);
    assert.equal(kindOf(text), 'none', text);
  }
  // A backslash ends the authority, as a slash does: this @ is in the path, not user info.
  assert.deepEqual(endpointOf('wss://h\\ws@x'), { kind: 'invalid' });
  // The legitimate @ stays legitimate.
  assert.deepEqual(endpointOf('wss://h/ws@x?y=a@b'), { kind: 'endpoint', address: 'wss://h/ws@x?y=a@b' });
});

test('endpointOf: a clean ws or wss endpoint is accepted in its canonical spelling; anything carrying a credential is refused as a credential; the rest is invalid', () => {
  for (const [text, address] of [
    ['ws://h:9899', 'ws://h:9899'], ['  wss://mac.tail.ts.net/ws  ', 'wss://mac.tail.ts.net/ws'], ['WSS://h/ws', 'wss://h/ws'],
    ['ws://h:9899/', 'ws://h:9899'], ['wss://h/ws/', 'wss://h/ws/'], ['ws://[::1]:19900', 'ws://[::1]:19900'],
    ['wss://h/ws?region=eu&&x', 'wss://h/ws?region=eu&&x'], ['ws://192.168.1.5:9899', 'ws://192.168.1.5:9899'],
  ] as const) assert.deepEqual(endpointOf(text), { kind: 'endpoint', address }, text);
  for (const text of [
    'ws://h:9899?token=T', 'ws://h:9899?token=&socket=', 'https://app.example/?addr=ws://h:1&token=T', 'https://app.example/?token=T',
    'ws://h/ws#?token=T', 'wss://h/ws?%74oken=T', 'text ?token=T', 'token=T', 'wss://h/ws?x=1&TOKEN=T', 'ws://?token=T',
  ]) assert.deepEqual(endpointOf(text), { kind: 'credential' }, 'a credential, and nothing echoed');
  for (const text of [
    '', '   ', 'h:9899', '192.168.1.5:9899', 'http://h:9899', 'https://h/ws', 'ftp://h', 'ws://', 'ws:///', 'ws://%ZZ', 'ws://h:99999',
    'ws://h:9899 extra', 'ws://h/ws#frag', 'https://app.example/?addr=ws://h:1',
  ]) assert.deepEqual(endpointOf(text), { kind: 'invalid' }, JSON.stringify(text));
  assert.doesNotMatch(JSON.stringify(endpointOf('ws://h:9899?token=SECRET')), /SECRET/u, 'the result never carries the text');
});

test('the module neither logs nor leaves a trace of what it parses', async () => {
  const source = await readFile(new URL('./connection-link.ts', import.meta.url), 'utf8');
  assert.doesNotMatch(source, /console\.|localStorage|sessionStorage|document\.|window\./u);
});
