// Board #282 (ruling 282-1 (3)), from #253's own readers: which test files must load scripts/test-preload.mjs as their
// FIRST statement, so that a direct run of one (`node --test <file>`, `node <file>`) meets the host refusal before its
// body. Generated, no list: a test file under scripts/, OR one whose text ROAD matches (a road to a process or to a
// scripts module); and, second amendment to 282-1, a test HARNESS: a non-test module under src/lib/test/ whose own
// text imports vite or jsdom (the mount and render tiers' node side; the stand-ins Vite bundles into a page import
// neither), so every test that imports one is refused before its body or the harness's work. ROAD is ONE constant
// with two uses: this class and #253's process witness (test-git.test.ts). Pinned by scripts/host-guard.test.ts.
import { globSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { GLOBS } from './test-node.mjs';

export const REPO = fileURLToPath(new URL('..', import.meta.url));
/** A road to a process or to production git (#253, ruling 253-3 (1)): child_process, or an import of a scripts .mjs module. */
export const ROAD = /child_process|from '\.\/[^']+\.mjs'|from '(?:\.\.\/)+scripts\/[^']+\.mjs'/u;

/** Every test file of the suite's globs, repo-relative, sorted. */
export const testFiles = () => GLOBS.flatMap((g) => globSync(g, { cwd: REPO })).sort();

/** The file's FIRST STATEMENT, as the TypeScript parser reads it, is the preload's import (rulings 253-4 (2), 253-6
 * (a)): text inside a comment or a template is no statement, and any other statement first (another import, a
 * re-export, code) leaves the file unprotected. `file` is the importing file, repo-relative. */
export function importsFirst(text, file) {
  const first = ts.createSourceFile('t.ts', text, ts.ScriptTarget.Latest, false, ts.ScriptKind.TS).statements[0];
  if (!first || !ts.isImportDeclaration(first) || first.importClause || !ts.isStringLiteral(first.moduleSpecifier)) return false;
  // RELATIVE only (ruling 253-7 (1)): a bare 'test-preload.mjs' is a package to node, never this file.
  if (!/^\.\.?\//u.test(first.moduleSpecifier.text)) return false;
  // The RESOLVED path, so a test file anywhere in the tree names the one module by its own relative spelling.
  return resolve(REPO, dirname(file), first.moduleSpecifier.text) === resolve(REPO, 'scripts/test-preload.mjs');
}

/** The class of test files (ruling 282-1 (3)): under scripts/, or reached by ROAD. */
export const inClass = (file, text) => file.startsWith('scripts/') || ROAD.test(text);

/** A test harness (282-1, second amendment, as amended by note 34): a non-test module under src/lib/test/ that reaches
 * vite or jsdom, as the TypeScript parser reads it: a static import (any quote; a side-effect or type-only import too),
 * a re-export, or a dynamic import() whose specifier is a string literal. A comment or a string is no import; a
 * specifier that is not a literal is a named limit. */
export function isHarness(file, text) {
  if (!file.startsWith('src/lib/test/') || /\.test\./u.test(file)) return false;
  const named = (n) => !!n && ts.isStringLiteralLike(n) && HARNESS_MODULES.includes(n.text);
  let found = false;
  const walk = (node) => {
    if (found) return;
    // A static import (a side-effect, a type-only one too) or a re-export, and a dynamic import() call.
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && named(node.moduleSpecifier)) found = true;
    else if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword && named(node.arguments[0])) found = true;
    else ts.forEachChild(node, walk);
  };
  walk(ts.createSourceFile('h.ts', text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS));
  return found;
}
const HARNESS_MODULES = ['vite', 'jsdom'];
/** Every module under src/lib/test/ that could be a harness, repo-relative, sorted. */
export const harnessCandidates = () => globSync('src/lib/test/**/*.{ts,js,mjs}', { cwd: REPO }).sort();

/** Of `entries` ([file, text] pairs, test files and harness candidates alike), the files that must load the preload
 * first and do not. */
export const missingPreload = (entries) => entries
  .filter(([f, t]) => (/\.test\./u.test(f) ? inClass(f, t) : isHarness(f, t)) && !importsFirst(t, f))
  .map(([f]) => f);
