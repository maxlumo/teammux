#!/usr/bin/env node
// Board #243 (ruling 243-7 (1)(d)): the app's reader on many links at once, for link_tests.rs's corpus row
// (every address tmm accepts gives a link the app reads back to the same address, token and socket). Reads a JSON
// array of links from the file named by argv[2]; prints a JSON array with, for each, what the app's own
// parseConnectionLink makes of it: { kind, address, token, socket } (the last three only for a `link`).
import { readFileSync } from 'node:fs';
import { parseConnectionLink } from '../src/lib/core/connection-link.ts';

const links = JSON.parse(readFileSync(process.argv[2], 'utf8'));
process.stdout.write(JSON.stringify(links.map((l) => {
  const p = parseConnectionLink(l);
  return p.kind === 'link' ? { kind: p.kind, address: p.link.address, token: p.link.token, socket: p.link.socket } : { kind: p.kind };
})));
