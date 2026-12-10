// The pre-login frame (board #235, plan docs/exec-plans/2026-12-08-per-device-login.md § 4
// "Negotiation, no downgrade"). The gateway's first frame names the login version and the auth
// kinds it accepts (`version`, `auth`); its text, exactly as received, is the Noise prologue
// (board #236). Mirrors `wire::noise_prologue` and `probe::auth_choice` in src-tauri.

/** The prologue's label; the same bytes as `wire::NOISE_PROLOGUE_LABEL`. */
const PROLOGUE_LABEL = 'tmm-noise-v1\u0000';

/** The Noise prologue for a session whose pre-login frame was `frame`, its text exactly as
 * received (`event.data`): the label, then the frame's UTF-8 bytes. */
export function noisePrologue(frame: string): Uint8Array {
  return new TextEncoder().encode(PROLOGUE_LABEL + frame);
}

/** The login protocol version this client speaks; the same as `wire::LOGIN_VERSION`. */
export const LOGIN_VERSION = 1;

export type AuthChoice = { kind: 'token' } | { kind: 'device' } | { kind: 'refused'; reason: string };

/** How this client logs in, from the parsed frame: the ONE rule (ruling 235-2). A frame naming a
 * login `version` greater than this client knows stops before any proof (absent = 0). A client
 * offers ONLY a kind the gateway listed: with a device key, `device` (not listed: refused, a
 * downgraded or replaced gateway, and the token is never offered); without one, `token` (not
 * listed: this gateway needs pairing, and no proof is sent; until S3b builds the pairing
 * commands, the message names none, ruling 235-3). A frame without `auth` (an older
 * gateway) reads as ["token"]; a PRESENT `auth` that is not a list of strings, or a present
 * `version` that is not a non-negative integer, stops first: the frame cannot be read (235-4). */
export function chooseAuth(frame: unknown, holdsDeviceKey: boolean): AuthChoice {
  const f = (frame ?? {}) as { auth?: unknown; version?: unknown };
  // Ruling 235-4: only an ABSENT field takes the legacy reading; a present one of another shape
  // is a frame this client cannot read. Validity first, then the version, then the kind.
  const versionOk = !('version' in f) || (Number.isInteger(f.version) && (f.version as number) >= 0);
  const authOk = !('auth' in f) || (Array.isArray(f.auth) && f.auth.every((k) => typeof k === 'string'));
  if (!versionOk || !authOk) return { kind: 'refused', reason: "this gateway's login frame cannot be read: update this app" };
  const version = 'version' in f ? (f.version as number) : 0;
  if (version > LOGIN_VERSION) return { kind: 'refused', reason: 'this gateway speaks a newer login: update this app' };
  const offered = 'auth' in f ? (f.auth as string[]) : ['token'];
  if (holdsDeviceKey) {
    if (offered.includes('device')) return { kind: 'device' };
    return { kind: 'refused', reason: 'this gateway no longer offers the device login: it was downgraded or replaced' };
  }
  if (offered.includes('token')) return { kind: 'token' };
  return { kind: 'refused', reason: 'this gateway needs pairing, and this version of the app cannot pair yet: update it' };
}
