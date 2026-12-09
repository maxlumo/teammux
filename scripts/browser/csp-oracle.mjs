#!/usr/bin/env node
// Board #238 (ruling 238-4 (1)): parse5's reading of many documents at once, for ui.rs's property row (the Rust
// finder is never looser than the HTML standard's parser). Reads a JSON array of base64 documents from the file
// named by argv[2]; prints a JSON array with, for each, the hashes its inline scripts get (csp.mjs scriptHashes).
// A document is decoded as UTF-8 with replacement, as ui.rs reads it (from_utf8_lossy).
import { readFileSync } from 'node:fs';
import { scriptHashes } from './csp.mjs';

const docs = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const decoder = new TextDecoder('utf-8');
process.stdout.write(JSON.stringify(docs.map((b64) => scriptHashes(decoder.decode(Buffer.from(b64, 'base64'))))));
