/*
 * node tests/all.mjs [folder]
 *
 * Every test there is, and which code ran in all of them. It copies the site to a folder next to a copy
 * of the docs and builds it there twice, once with the real documents and once with the odd ones, so a
 * dev server in here notices nothing. PLAYWRIGHT and CHROME are as in lib.mjs.
 */
import { spawn } from 'node:child_process';
import {
  chmodSync,
  constants,
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, relative } from 'node:path';
import { report } from './coverage.mjs';

const HERE = join(import.meta.dirname, '..');
const BOX = process.argv[2] ?? join(tmpdir(), 'lotaki-site-tests');
const SITE = join(BOX, 'site');
const DOCS = join(BOX, 'docs');
const COVER = join(BOX, 'cover');
const PORT = Number(process.env.PORT ?? 3457);

/** Runs something and gives back whether it went well. */
function run(args, more = {}, quiet = false, cwd = SITE) {
  let words = '';
  const child = spawn(process.execPath, args, {
    cwd,
    env: { ...process.env, ...more },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  child.stdout.on('data', (d) => (words += d));
  child.stderr.on('data', (d) => (words += d));
  const done = new Promise((end) =>
    child.on('exit', (code) => {
      if (code || !quiet) process.stdout.write(words);
      end({ fine: !code, words });
    }),
  );
  return { child, done };
}

function copy() {
  const lock = 'pnpm-lock.yaml';
  const same =
    existsSync(join(SITE, lock)) &&
    readFileSync(join(SITE, lock), 'utf8') === readFileSync(join(HERE, lock), 'utf8');
  const keep = new Set(['node_modules', '.next', 'tsconfig.tsbuildinfo', 'next-env.d.ts']);
  clear();
  rmSync(COVER, { recursive: true, force: true });
  if (!same) {
    rmSync(BOX, { recursive: true, force: true });
    cpSync(join(HERE, 'node_modules'), join(SITE, 'node_modules'), {
      recursive: true,
      verbatimSymlinks: true,
      mode: constants.COPYFILE_FICLONE,
    });
  }
  for (const part of ['app', 'components', 'lib', 'tests', 'themes', 'public'])
    rmSync(join(SITE, part), { recursive: true, force: true });
  cpSync(HERE, SITE, {
    recursive: true,
    filter: (from) => relative(HERE, from) !== basename(from) || !keep.has(basename(from)),
  });
}

/** Names that not every computer can keep, so they're only made here. */
const NAMES = {
  'C#.md': 'C-',
  'what?.md': 'what-',
  '(group).md': '-group-',
  '[slug].md': '-slug-',
  'a\\b.md': 'a-b',
  '%zz.md': '-zz',
  'x.txt.md': 'x-txt',
  'other.mdx': 'other',
  'BIG.MD': 'BIG',
  'café 日本.md': 'caf%C3%A9-%E6%97%A5%E6%9C%AC',
};
/** More than a folder can hold, once it's written as an address. */
const FAR = Array(6).fill('長い名前のフォルダ').join('/');
const LONG = [
  ['データベースの設計についての長い会議の記録と決定事項のまとめ第二版.md', 'A long name'],
  ['データベースの設計についての長い会議の記録と決定事項のまとめ第三版.md', 'Another one'],
  [`${'a'.repeat(248)}.md`, 'A plain one'],
  [`${FAR}/end.md`, 'Far away'],
];
/** What can't be opened: files, a folder, and a link to nowhere. */
const LOCKED = ['locked.md', 'sub/locked.md', 'locked.png', 'closed'];

function clear() {
  for (const name of LOCKED) if (existsSync(join(DOCS, name))) chmodSync(join(DOCS, name), 0o700);
  rmSync(DOCS, { recursive: true, force: true });
}

function documents(build) {
  clear();
  const from = build === 'odd' ? join(HERE, 'tests/odd') : join(HERE, '../docs');
  cpSync(from, DOCS, { recursive: true });
  if (build !== 'odd') return;
  const write = (name, words) => writeFileSync(join(DOCS, name), words);
  for (const name of Object.keys(NAMES)) write(name, `# A hard name\n\nIt's called \`${name}\`.\n`);
  for (const name of ['LOUD.PNG', '100%.png', 'what?.png', 'locked.png'])
    cpSync(join(from, 'dot.png'), join(DOCS, name));
  mkdirSync(join(DOCS, 'closed'));
  for (const name of ['locked.md', 'sub/locked.md', 'closed/inside.md']) write(name, '# Secret\n');
  for (const name of LOCKED) chmodSync(join(DOCS, name), 0);
  symlinkSync('nowhere.md', join(DOCS, 'nothing.md'));
  symlinkSync('..', join(DOCS, 'sub/up'));
  // more than the reader can take
  write('deep.md', `# Deep\n\n${'> '.repeat(3000)}DEEPTEXT\n`);
  write('steps.md', `# Steps\n\n${'> '.repeat(400)}STEPSTEXT\n`);
  for (const [file, name] of LONG) {
    mkdirSync(join(DOCS, dirname(file)), { recursive: true });
    write(file, `# ${name}\n\nLONGTEXT\n`);
  }
  mkdirSync(join(DOCS, 'many'));
  for (let n = 1; n <= 30; n++) write(`many/${n}.md`, `# Number ${n}\n`);
}

const next = 'node_modules/next/dist/bin/next';
// Node writes down what ran when it ends by itself, so a request to stop has to be a normal end
const politely = 'data:text/javascript,process.on("SIGTERM",()=>process.exit())';

async function check(build, port, suites, extra) {
  const site = `http://localhost:${port}`;
  const cover = { NODE_V8_COVERAGE: join(COVER, 'node'), SITE_BUILD: `.next-${build}` };
  const server = run(['--import', politely, next, 'start', '-p', `${port}`], cover, true);
  for (let i = 0; i < 100 && !(await fetch(site).catch(() => 0)); i++)
    await new Promise((later) => setTimeout(later, 200));
  const more = { SITE: site, COVER, SITE_BUILD: `.next-${build}`, ...extra };
  let fine = true;
  for (const [suite, parts] of suites) {
    const all = Array.from({ length: parts }, (_, i) =>
      run([`tests/${suite}.mjs`], { ...more, PART: `${i + 1}/${parts}` }),
    );
    fine = (await Promise.all(all.map((r) => r.done))).every((r) => r.fine) && fine;
  }
  server.child.kill();
  await server.done;
  return fine;
}

/** What a build has to say about the odd documents, so you hear about what's missing on a page. */
const pictures = {
  pictures: ['gone.png', 'gone2.png', 'gone3.png', 'mailto:a.png', '%zz.png', 'ai.md'],
};
pictures.names = ['Dot.png', '../site/app/icon.svg', '/gone.svg', 'locked.png'];
pictures.html = ['gone4.png'];
const links = {
  zebra: ['gone.md', '/Users/somebody/docs/ai.md'],
  links: ['gone.md?plain=1', 'gone.markdown', 'gone.mdx', 'AI.md'],
};
const each = (all, words) =>
  Object.entries(all).flatMap(([page, names]) => names.map((name) => `${page}.md ${words(name)}`));
const SAYS = [
  ...each(links, (name) => `links to ${name}, which has no page.`),
  ...each(pictures, (name) => `can't show ${name}. It takes a PNG,`),
  ...['locked.md', 'sub/locked.md', 'closed/', 'nothing.md'].map(
    (name) => `docs/${name} can't be opened, so it isn't on the site.`,
  ),
  "deep.md is shown as it's written: Maximum call stack size exceeded",
  "steps.md is shown as it's written: it's more than 300 levels deep",
  'said.md says more than its page. Look for: MISPLACED',
  'drawn-title.md has a picture to share without its title: ',
];

/** What the build may say about a document, wherever it says it. */
const ABOUT =
  /^.*( links to .*, which has no page|can't show .* It takes a PNG|can't be opened|is shown as it's written|says more than its page|has a picture to share without).*$/gm;

/** The same documents while you're writing them. One that stops a page there stops all of them. */
async function develop(port) {
  const site = `http://localhost:${port}`;
  const more = { SITE_BUILD: '.next-dev' };
  const server = run([join('site', next), 'dev', 'site', '-p', `${port}`], more, true, BOX);
  let front = '';
  for (let i = 0; i < 100 && !front; i++) {
    await new Promise((later) => setTimeout(later, 300));
    front = await fetch(`${site}/docs`).then(
      (r) => (r.ok ? r.text() : ''),
      () => '',
    );
  }
  const pages = ['/', ...new Set(front.match(/(?<=href=")\/docs\/[^"#]+/g))];
  const wrong = [];
  for (const page of pages) if (!(await fetch(site + page)).ok) wrong.push(page);
  // what you do while it runs, and what the page has to say after that
  const change = async (what, page, words, act) => {
    act();
    const now = await fetch(`${site}/docs/${page}`);
    const shown = `${now.status} ${await now.text()}`;
    if (!shown.includes(words)) wrong.push(what);
  };
  const at = (name) => join(DOCS, name);
  const picture = '# New\n\n![A DOT](new.png)\n';
  await change('a new document', 'new', '<p>A DOT<', () => writeFileSync(at('new.md'), picture));
  await change('a new picture', 'new', '<img src="/pictures/', () =>
    cpSync(at('dot.png'), at('new.png')),
  );
  const [src = ''] =
    /\/pictures\/\w+\.png/.exec(await (await fetch(`${site}/docs/new`)).text()) ?? [];
  if (!(await fetch(site + src)).headers.get('content-type')?.startsWith('image/')) wrong.push(src);
  if ((await fetch(`${site}/pictures/none.png`)).status !== 404) wrong.push('/pictures/none.png');
  await change('no picture', 'new', '<p>A DOT<', () => rmSync(at('new.png')));
  await change('other words', 'new', 'OTHERWORDS', () => writeFileSync(at('new.md'), 'OTHERWORDS'));
  await change('as many other words', 'new', 'OTHERNAMES', () =>
    writeFileSync(at('new.md'), 'OTHERNAMES'),
  );
  // one that's too much for the reader, and what becomes of the others
  await change('too deep', 'new', 'TOODEEP', () =>
    writeFileSync(at('new.md'), `${'> '.repeat(3000)}TOODEEP`),
  );
  for (const page of ['/docs', '/docs/ai', '/docs/new.md', '/llms.txt', '/api/search?query=ai'])
    if (!(await fetch(site + page)).ok) wrong.push(`${page} next to one that is too deep`);
  await change('no document', 'new', '404 ', () => rmSync(at('new.md')));
  // two with the same name, and then one of them has it to itself
  writeFileSync(at('new.markdown'), 'FIRSTONE');
  await change('the same name', 'new-2', 'SECONDONE', () =>
    writeFileSync(at('new.md'), 'SECONDONE'),
  );
  await change('the name is free', 'new', 'SECONDONE', () => rmSync(at('new.markdown')));
  server.child.kill();
  await server.done;
  const good = pages.length > 40 && !wrong.length;
  console.log(good ? `${pages.length} pages while developing` : `FAIL while developing: ${wrong}`);
  return good;
}

copy();
let { fine } = await run(['tests/theme.mjs'], { NODE_V8_COVERAGE: join(COVER, 'node') }).done;
fine = (await run(['--no-warnings', 'tests/plain.mjs']).done).fine && fine;
fine = (await run(['tests/marketing.mjs']).done).fine && fine;
fine = (await run(['tests/code.mjs']).done).fine && fine;
for (const build of ['real', 'odd']) {
  documents(build);
  const more = { NODE_V8_COVERAGE: join(COVER, 'node'), SITE_BUILD: `.next-${build}` };
  // from the folder above, because where you start it from shouldn't matter
  const built = await run([join('site', next), 'build', 'site'], more, true, BOX).done;
  if (!built.fine) process.exit(1);
  if (build !== 'odd') continue;
  const unsaid = SAYS.filter((words) => !built.words.includes(words));
  if (unsaid.length) fine = false;
  for (const words of unsaid) console.log(`FAIL the build doesn't say: ${words}`);
  const said = [...new Set(built.words.match(ABOUT))];
  const wrong = said.filter((line) => !SAYS.some((words) => line.includes(words)));
  if (wrong.length) fine = false;
  for (const line of wrong) console.log(`FAIL the build says: ${line}`);
}
fine =
  (await check('odd', PORT + 1, [['odd', 1]], {
    NAMES: JSON.stringify(NAMES),
  })) && fine;
fine = (await develop(PORT + 2)) && fine;
documents('real');
fine =
  (await check('real', PORT, [
    ['docs', 4],
    ['pages', 3],
  ])) && fine;
if (!(await report(SITE, COVER))) fine = false;
process.exitCode = fine ? 0 : 1;
