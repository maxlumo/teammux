// The connection link (board #401, #175): ONE format for a connection that
// travels outside the app. What the app WRITES is the gateway's own web page,
// carrying the connection after the `#`:
//
//   <http|https>://host[:port]<page dir>#?addr=<gateway address>&token=<token>&socket=<tmux socket>
//
// e.g. `http://192.168.1.5:9899/#?addr=ws%3A%2F%2F192.168.1.5%3A9899&token=T&socket=`
// or `https://mac.tail.ts.net/#?addr=wss%3A%2F%2Fmac.tail.ts.net%2Fws&token=T&socket=%2Ftmp%2Fsock`.
// The page is derived from the gateway address ALONE (ws → http, wss → https,
// the address's directory: the inverse of `defaultConnectionAddress`), never
// from the page the app runs from (#399). A browser opens it, and the page the
// gateway serves connects to the address in `addr`, exactly as shared. The
// credentials sit after `#`, the part of a URL a browser never sends to a
// server or a proxy log. All three parameters are always written (an empty
// value means "none": it clears the field it is pasted over), so a built link
// is always recognisable as a link. A bare address, typed by hand, is not one.
// Pasting it into any address field fills address, token and socket (the field
// keeps only the address — the token never stays in plain view).
//
// The parser reads that form, which is the old hash row below, and every form
// people already hold:
//
//   <gateway address>?token=<token>&socket=<socket>            (#401's form)
//   <front end>/?addr=<gateway address>&token=<token>&socket=<socket>
//
// where `address=` and `server=` are aliases of `addr=`, and the parameters may
// sit in the `#hash?` part. One parser reads them all (`parseConnectionLink`)
// and one builder writes the page form (`buildConnectionLink`); nothing else in
// the app spells either. Pure, framework-free, and it never logs or throws on
// its input: a token is a secret.
//
// The endpoint's own query (`wss://h/ws?x=1&&y`) survives byte for byte. What it
// cannot hold is a `token` or `socket` key: that would be indistinguishable
// from the credentials, so the builder refuses it and the parser calls such a
// link unusable. Neither ever echoes the text it was given.
//
// ONE reading of a credential key (`credentialKeyOf`: percent-decoded, case
// folded) serves every boundary, so a `none` answer is PROVABLY free of
// credentials: whatever the parser does not take as a link is checked once
// more, whole (query, hash and free text), and refused if it carries one.

export interface ConnectionLink {
  /** The gateway address, canonical (a lone trailing `/` dropped). Never empty. */
  address: string;
  /** `null` when the link has no `token` parameter; an empty one is `''`. */
  token: string | null;
  /** `null` when the link has no `socket` parameter; an empty one is `''`. */
  socket: string | null;
}

/** What `parseConnectionLink` found in a text.
 *  - `none`: not a link and carrying no credential: leave it as typed.
 *  - `link`: a usable connection.
 *  - `unusable`: carries a credential, but must not be used or kept in view:
 *    `address-credential` (the endpoint itself holds a token or socket or URL
 *    user info, e.g. a credential in the fragment of a decoded `addr`),
 *    `no-address` (credentials without a usable server: the old token-only
 *    link, a link naming no host, free text with a `?token=` in it, a
 *    credential in a hash), `ambiguous` (a repeated `token`/`socket` key, or
 *    an endpoint query that already holds one) or `hidden` (the text holds a
 *    control or format character, which no address has: see `HIDDEN`). */
export type ParsedLink =
  | { kind: 'none' }
  | { kind: 'link'; link: ConnectionLink }
  | { kind: 'unusable'; reason: 'no-address' | 'ambiguous' | 'address-credential' | 'hidden' };

const NONE: ParsedLink = { kind: 'none' };
const NO_ADDRESS: ParsedLink = { kind: 'unusable', reason: 'no-address' };
const AMBIGUOUS: ParsedLink = { kind: 'unusable', reason: 'ambiguous' };
const ADDRESS_CREDENTIAL: ParsedLink = { kind: 'unusable', reason: 'address-credential' };
const HIDDEN_CHARACTERS: ParsedLink = { kind: 'unusable', reason: 'hidden' };

/** A control (Cc) or format (Cf) character: U+0000-001F, U+007F-009F, the soft
 * hyphen, the zero-width and direction marks, the word joiner. No address has
 * one, the URL parser does not strip most of them (it strips C0 only at the
 * ends, and not DEL, NEL, the soft hyphen or the zero-width characters), and
 * one in front of a scheme hides a whole `user:pw@host` from every reading
 * that starts at the scheme. So the door refuses them, whole, before anything
 * is read or shown. The whitespace `String.trim` takes off the ends is not
 * affected: it is gone before this is asked. */
const HIDDEN = /[\p{Cc}\p{Cf}]/u;
const HIDDEN_EVERYWHERE = /[\p{Cc}\p{Cf}]/gu;

/** THE reading of a credential key: the key of one `a=b` query segment,
 * percent-decoded and case-folded, is `token` or `socket`. (`?%74oken=` is a
 * token key; so is `TOKEN=`.) */
function credentialKeyOf(segment: string): 'token' | 'socket' | null {
  const key = (new URLSearchParams(segment).keys().next().value ?? '').toLowerCase();
  return key === 'token' || key === 'socket' ? key : null;
}

/** A raw query split into the segments that carry credentials and the rest,
 * which stays VERBATIM — empty segments and a lone `?` included — so an
 * endpoint query survives byte for byte. */
function splitQuery(rawQuery: string): { credentials: URLSearchParams; kept: string[]; repeated: boolean } {
  const kept: string[] = [];
  const credentials = new URLSearchParams();
  for (const segment of rawQuery.split('&')) {
    const key = credentialKeyOf(segment);
    if (key) credentials.append(key, new URLSearchParams(segment).values().next().value ?? '');
    else kept.push(segment);
  }
  return { credentials, kept, repeated: credentials.getAll('token').length > 1 || credentials.getAll('socket').length > 1 };
}

/** Does this text carry a credential parameter anywhere — in a query, in a
 * hash, in free text? The same key reading as the parser. */
export function carriesCredentialKey(text: string): boolean {
  return text.split(/[?&#\s]/u).some((piece) => piece.includes('=') && credentialKeyOf(piece) !== null);
}

/** The part of a location hash that is safe to keep as a route after a link
 * was taken from the address bar: what precedes any `?`, and nothing at all
 * when that still carries a credential (`#token=T`). */
export function routeOfHash(hash: string): string {
  const route = hash.split('?')[0] ?? '';
  return route === '#' || carriesCredentialKey(route) ? '' : route;
}

/** `ws://host:9899/` and `ws://host:9899` name the same gateway; the saved
 * registry holds the second spelling, so the link yields it. A path
 * (`wss://host/ws`) is kept as it is, and the scheme is lower case (the
 * connect form's own check is case-sensitive). */
function canonicalAddress(base: string): string {
  return base.replace(/^(wss?:\/\/[^/?#]+)\/$/iu, '$1').replace(/^(wss?):\/\//iu, (_, scheme: string) => `${scheme.toLowerCase()}://`);
}

/** Does this single-token text carry URL user info (`user@host`,
 * `user:pass@host`, `@host`)? The gateway authenticates by token, never by URL
 * user info, so user info is never a valid part of an endpoint — and a password
 * in one would be stored and shown in plain text in the address field.
 *
 * The authority is read as the standards URL parser reads it, TOLERANTLY: what
 * follows the scheme and ANY run of slashes or backslashes (a special scheme
 * ignores surplus ones: `wss:////user:pw@h` is user `user` at `h`), up to the
 * next `/`, `\`, `?` or `#`. This only CLASSIFIES text so a credential-bearing
 * one is removed from view; what is approved as an endpoint is stricter (see
 * `endpointOf`: exactly `scheme://host`, so the URL parser and this reading
 * cannot disagree about a text that passes). An `@` later in a path or query is
 * not user info.
 *
 * The reading is tolerant on purpose and is checked AGAINST the standards
 * parser rather than by it: a test asks `new URL` for the username and password
 * of a grid of texts and of a seeded fuzz (a backslash is a slash, surplus
 * slashes are skipped, tabs and newlines vanish, a space in user info is
 * encoded), and requires this to agree. Hidden characters are dropped first:
 * this only classifies, and a credential must not escape by being wrapped in
 * them (`parseConnectionLink` refuses such text outright; a decoded `addr` and a
 * saved address reach here without that door). Free text with spaces is not an
 * address and is not judged — except behind a `ws:`/`wss:`/`http:`/`https:`
 * start, which the parser reads whatever follows (`ws:// user:pw@h` is user
 * ` user`). */
function hasUserInfo(raw: string): boolean {
  const text = raw.replace(HIDDEN_EVERYWHERE, '').trim();
  if (!/^(?:wss?|https?):/iu.test(text) && /\s/u.test(text)) return false;
  const rest = text.replace(/^[a-z][a-z\d+.-]*:/iu, '').replace(/^[/\\]+/u, '');
  return (rest.split(/[/\\?#]/u, 1)[0] ?? '').includes('@');
}

/** Does the address name a host at all? `ws://?token=T`, `wss:///?token=T` and
 * `wss://%ZZ` are shaped like links and name no server. */
function hasHost(address: string): boolean {
  try { return new URL(address).hostname !== ''; } catch { return false; }
}

/** The gateway's own web page for a canonical endpoint (#175): ws gives http,
 * wss gives https, the same host and port, and the endpoint's path up to and
 * including its last `/` — the inverse of `defaultConnectionAddress`, which
 * takes a page's directory plus `ws`. No query: the endpoint's own query
 * travels inside `addr`. */
function pageOf(endpoint: string): string | null {
  const [, scheme = '', authority = '', path = ''] = /^(wss?):\/\/([^/?]+)([^?]*)/u.exec(endpoint) ?? [];
  // Serialised by the URL parser, so the page part is what a browser or a chat's
  // linkifier takes whole: a Unicode host in Punycode, a Unicode path
  // percent-encoded (validator note 20). `addr` keeps the address as saved.
  // It also lower-cases the host, drops a default port and resolves dot
  // segments; none of that reaches `addr`. Null when it cannot serialise one.
  try { return new URL(`${scheme === 'wss' ? 'https' : 'http'}://${authority}${path.slice(0, path.lastIndexOf('/') + 1) || '/'}`).href; } catch { return null; }
}

/** The link that carries `conn` out of the app, or `null` when the endpoint
 * cannot carry one (its query already holds `token` or `socket`, or it has a
 * fragment). All three parameters are always written, after the `#`, empty
 * when there is no value. */
export function buildConnectionLink(conn: { address: string; token?: string; socket?: string }): string | null {
  const endpoint = endpointOf(conn.address);
  if (endpoint.kind !== 'endpoint') return null;
  const page = pageOf(endpoint.address);
  if (!page) return null;
  const params = new URLSearchParams();
  params.set('addr', endpoint.address);
  params.set('token', conn.token ?? '');
  params.set('socket', conn.socket ?? '');
  return `${page}#?${params.toString()}`;
}

/** The parameters of the old form: those of the query, else of the `#hash?`
 * part (where a hash-routed front end puts them). */
function frontEndQuery(url: URL): string {
  if (url.search) return url.search.slice(1);
  const at = url.hash.indexOf('?');
  return at >= 0 ? url.hash.slice(at + 1) : '';
}

function classify(raw: string): ParsedLink {
  if (/\s/u.test(raw)) return NONE;
  if (/^wss?:\/\//iu.test(raw)) {
    const hash = raw.indexOf('#');
    const body = hash >= 0 ? raw.slice(0, hash) : raw;
    const q = body.indexOf('?');
    if (q < 0) return NONE;
    const { credentials, kept, repeated } = splitQuery(body.slice(q + 1));
    if (!credentials.size) return NONE;
    if (repeated) return AMBIGUOUS;
    // The endpoint is validated ONCE, by the same function that guards an
    // address-only field, wherever it was extracted from: a parsed link
    // guarantees a usable, credential-free address.
    const endpoint = endpointOf(canonicalAddress(body.slice(0, q)) + (kept.length ? `?${kept.join('&')}` : ''));
    if (endpoint.kind !== 'endpoint') return endpoint.kind === 'credential' ? ADDRESS_CREDENTIAL : NO_ADDRESS;
    return { kind: 'link', link: { address: endpoint.address, token: credentials.get('token'), socket: credentials.get('socket') } };
  }
  if (!/^[a-z][a-z\d+.-]*:\/\//iu.test(raw)) return NONE;                  // `host:9899?token=x` is no URL
  let url: URL;
  try { url = new URL(raw); } catch { return NONE; }
  const query = frontEndQuery(url);
  const params = new URLSearchParams(query);
  const addr = (params.get('addr') || params.get('address') || params.get('server') || '').trim();
  const { credentials, repeated } = splitQuery(query);
  if (!addr) return credentials.size ? NO_ADDRESS : NONE;
  if (repeated) return AMBIGUOUS;
  let address = addr;
  if (!/^wss?:\/\//iu.test(address)) {
    // A scheme-less `host:port` is read with the link's own scheme; an address
    // that HAS another scheme (`http://h`) is not a WebSocket gateway, and is not
    // turned into `wss://http://h`.
    if (/^[a-z][a-z\d+.-]*:\/\//iu.test(address)) return NO_ADDRESS;
    address = (url.protocol === 'https:' ? 'wss://' : 'ws://') + address;
  }
  // The decoded `addr` is an endpoint like any other: a fragment, an encoded
  // credential key or a missing host in it makes the whole link unusable, and
  // the outer token is never taken as approval to connect to a repaired target.
  const endpoint = endpointOf(address);
  if (endpoint.kind !== 'endpoint') return endpoint.kind === 'credential' ? ADDRESS_CREDENTIAL : NO_ADDRESS;
  return { kind: 'link', link: { address: endpoint.address, token: credentials.get('token'), socket: credentials.get('socket') } };
}

/**
 * What a pasted or opened text is. A bare address (`ws://host:9899`,
 * `host:9899`) is `none`: it carries no credential parameter, and the field
 * keeps it as typed.
 *
 *   - `ws://` / `wss://` whose query has a `token` or `socket` key (by
 *     PRESENCE: an empty value counts and clears): the new form. Other query
 *     parameters stay part of the address, verbatim.
 *   - any other absolute URL with `addr`, `address` or `server`: the old
 *     front-end form. An address without a scheme is read with the link's own
 *     (`https:` → `wss://`, else `ws://`). Without an address, a `token` or
 *     `socket` key makes it `unusable` (`no-address`): the old token-only link.
 *   - anything else that still carries a credential key — in a hash, in free
 *     text — is `unusable` too: a `none` answer is provably credential-free.
 */
export function parseConnectionLink(text: string): ParsedLink {
  const raw = text.trim();
  if (!raw) return NONE;
  if (HIDDEN.test(raw)) return HIDDEN_CHARACTERS;
  const parsed = classify(raw);
  if (parsed.kind !== 'none') return parsed;
  if (carriesCredentialKey(raw)) return NO_ADDRESS;
  return hasUserInfo(raw) ? ADDRESS_CREDENTIAL : parsed;
}

/** What `endpointOf` found in a text. */
export type Endpoint =
  | { kind: 'endpoint'; address: string }
  | { kind: 'credential' }
  | { kind: 'invalid' };

/**
 * Is this text a clean gateway endpoint — the kind of address a form may keep
 * as an address (board #402's "Add address")? Exported and stable: it is the
 * one validator of an address-only field.
 *
 *   - `endpoint`: a whole `ws://` or `wss://` URL with a usable host and, if
 *     it has one, a valid port; no whitespace, no fragment, and no credential
 *     key anywhere. `address` is canonical (lower-case scheme, a lone `/`
 *     after the host dropped, everything else byte for byte), so it compares
 *     with a saved address.
 *   - `credential`: the text carries a `token` or `socket` key — a new link, an
 *     old front-end link, free text — read with the one key reading, or URL user
 *     info (`user@host`, `user:pass@host`; the gateway authenticates by token,
 *     never by user info). It is never an address, and nothing here echoes it.
 *   - `invalid`: everything else (`http://`, a bare host, a bad port, an empty
 *     host, a fragment, an empty string). No scheme guessing: a caller that
 *     wants `host:port` read as `ws://host:port` adds the scheme first.
 */
export function endpointOf(text: string): Endpoint {
  const raw = text.trim();
  if (carriesCredentialKey(raw) || hasUserInfo(raw)) return { kind: 'credential' };
  // A canonical endpoint is `ws://` or `wss://` and then a host: no surplus
  // slashes, no backslash, no whitespace, no fragment — syntax the URL parser would
  // quietly repair into something other than what was typed.
  if (!/^wss?:\/\/[^/\\]/iu.test(raw) || /\s/u.test(raw) || HIDDEN.test(raw) || raw.includes('#') || raw.includes('\\')) return { kind: 'invalid' };
  const address = canonicalAddress(raw);
  return hasHost(address) ? { kind: 'endpoint', address } : { kind: 'invalid' };
}

/** Did this `input` event insert a whole text at once — a paste, a drop, or an
 * on-screen keyboard committing a clipboard suggestion — rather than one
 * typed character? A link is split only on such a boundary (and when the field
 * is committed); ordinary typing stays plain editable text. */
export function isBulkInsert(event: { inputType?: string; data?: string | null }): boolean {
  const type = event.inputType ?? '';
  if (type === 'insertFromPaste' || type === 'insertFromDrop' || type === 'insertFromYank' || type === 'insertReplacementText') return true;
  return type === 'insertText' && (event.data?.length ?? 0) > 1;
}
