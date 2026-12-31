/*
 * pnpm test: the rules, three builds, a browser on each of them, and what of the code ran in all that. The
 * tests of a plugin's screens are in screens/, in a file for each plugin.
 * It uses .cover/ and free ports, so it's fine to run while a dev server is up.
 */
import { spawn } from 'node:child_process';
import { cpSync, globSync, rmSync } from 'node:fs';
import path from 'node:path';
import { report } from './coverage.mjs';
import { COVER, ROOT } from './lib.mjs';

const OUTSIDE = '@studio-test/outside';
const env = { ...process.env, STUDIO_COVERAGE: '', NODE_V8_COVERAGE: path.join(COVER, 'node') };

/** Runs something with Node. A build only says something when it fails. */
const run = (args, more, quiet) =>
  new Promise((done) => {
    let words = '';
    const child = spawn(process.execPath, args, {
      cwd: ROOT,
      env: { ...env, ...more },
      stdio: ['ignore', quiet ? 'pipe' : 'inherit', quiet ? 'pipe' : 'inherit'],
    });
    child.stdout?.on('data', (d) => (words += d));
    child.stderr?.on('data', (d) => (words += d));
    child.on('exit', (code) => {
      if (code && quiet) console.error(words);
      done(!code);
    });
  });

/** Next.js builds in .next/ whatever the edition is, so it's one after another. */
async function build() {
  for (const edition of ['standard', 'example', OUTSIDE]) {
    const more = { STUDIO_COVERAGE: '1', STUDIO_EDITION: edition };
    if (!(await run(['node_modules/next/dist/bin/next', 'build'], more, true))) return false;
  }
  return true;
}

const installed = path.join(ROOT, 'node_modules', OUTSIDE);
rmSync(COVER, { recursive: true, force: true });
cpSync(path.join(ROOT, 'tests/outside-edition'), installed, { recursive: true });
let fine;
try {
  const test = (...files) => run(['--test', '--test-reporter=spec', ...files]);
  const [rules, built] = await Promise.all([test('tests/rules.test.mjs'), build()]);
  const screens = globSync('tests/screens/*.test.mjs', { cwd: ROOT });
  fine = built && (await test('tests/browser.test.mjs', ...screens)) && rules;
} finally {
  rmSync(installed, { recursive: true });
}
if (!report()) fine = false;
process.exitCode = fine ? 0 : 1;
