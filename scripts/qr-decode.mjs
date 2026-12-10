#!/usr/bin/env node
// Board #243: decode a QR bitmap with the app's own decoder (the `qr` package the scan uses), for the Rust row
// that checks `tmm`'s terminal QR (src-tauri/src/gateway/link_tests.rs). Args: an RGBA file, its width, its height.
// Prints the decoded text, nothing else.
import { readFileSync } from 'node:fs';
import decodeQR from 'qr/decode.js';

const [file, width, height] = process.argv.slice(2);
process.stdout.write(decodeQR({ width: Number(width), height: Number(height), data: new Uint8Array(readFileSync(file)) }));
