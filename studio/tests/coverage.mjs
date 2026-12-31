/*
 * Which part of Studio's own code ran, in Node, while building and in the browser, all added up.
 *
 * V8 counts how often each stretch of the code it was given ran. For a plain Node file that's the file
 * itself. For a build it's a chunk, and the chunk's source map says where each piece of it was written.
 * A piece counts as run when it ran in any of the places it ended up in. A file that never came up at
 * all counts as not run, so nothing is left out without being named.
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { COVER, ROOT } from './lib.mjs';

const FOLDERS = ['app', 'core', 'plugins', 'connections', 'editions', 'scripts'];
const FILES = [
  'next.config.mjs',
  ...FOLDERS.flatMap((folder) =>
    readdirSync(path.join(ROOT, folder), { recursive: true })
      .filter((f) => /\.(tsx?|mjs)$/.test(f))
      .map((f) => `${folder}/${f}`),
  ),
];

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
/** The numbers in one entry of a source map. */
function numbersIn(entry) {
  const numbers = [];
  let value = 0;
  let shift = 0;
  for (const letter of entry) {
    const bits = LETTERS.indexOf(letter);
    value += (bits & 31) << shift;
    shift += 5;
    if (bits & 32) continue;
    numbers.push(value & 1 ? -(value >> 1) : value >> 1);
    value = shift = 0;
  }
  return numbers;
}

/** Every piece in a source map: where it is in the chunk, and where it was written. */
export function* piecesOf(map, top = { line: 0, column: 0 }) {
  if (map.sections) {
    for (const { offset, map: part } of map.sections) yield* piecesOf(part, offset);
    return;
  }
  let [source, line, column] = [0, 0, 0];
  for (const [n, entries] of map.mappings.split(';').entries()) {
    let at = n ? 0 : top.column;
    for (const entry of entries.split(',').filter(Boolean)) {
      const [by, bySource, byLine, byColumn] = numbersIn(entry);
      at += by;
      if (bySource === undefined) continue;
      source += bySource;
      line += byLine;
      column += byColumn;
      yield { line: top.line + n, column: at, source: map.sources[source], from: { line, column } };
    }
  }
}

/** Where each line starts, for turning a line and a column into one number. */
const startsOf = (lengths) => {
  let at = 0;
  return lengths.map((length) => (at += length + 1) - length - 1);
};
const lengthsOf = (text) => text.split('\n').map((l) => l.length);

/**
 * How often each character ran. Inner stretches come later, and they know better. What V8 doesn't mention
 * didn't run: asked a second time, it leaves out everything that stood still since the first. And now and
 * then it only knows that a function ran and not which parts of it, which says nothing about the parts.
 */
function countsOf(functions, length) {
  const counts = new Int32Array(length);
  const all = functions.flatMap(({ ranges, isBlockCoverage }) =>
    isBlockCoverage ? ranges : [{ ...ranges[0], count: 0 }],
  );
  all.sort((a, b) => a.startOffset - b.startOffset || b.endOffset - a.endOffset);
  for (const { startOffset, endOffset, count } of all) counts.fill(count, startOffset, endOffset);
  return counts;
}

export const files = new Map();
const fileFor = (name) => {
  if (!files.has(name)) {
    const text = readFileSync(path.join(ROOT, name), 'utf8');
    files.set(name, {
      text,
      starts: startsOf(lengthsOf(text)),
      pieces: new Set(),
      // one for each character that ran somewhere
      ran: new Uint8Array(text.length),
      functions: new Map(),
    });
  }
  return files.get(name);
};
const note = (functions, at, ran) => functions.set(at, functions.get(at) || ran);

/** Node ran the file as it is on disk, with the types blanked out. Every word in it is a piece. */
function addPlain(name, functions) {
  const file = fileFor(name);
  const code = name.endsWith('.mjs') ? file.text : stripTypeScriptTypes(file.text);
  const counts = countsOf(functions, code.length);
  for (const { index } of withoutComments(code).matchAll(/[\w$'"`]+/g)) file.pieces.add(index);
  counts.forEach((count, at) => (file.ran[at] ||= +(count > 0)));
  for (const { functionName, ranges } of functions)
    if (ranges[0].startOffset || functionName) note(file.functions, ranges[0].startOffset, ranges[0].count > 0);
}
const blank = (words) => words.replace(/[^\n]/g, ' ');
const withoutComments = (code) => code.replace(/\/\*[\s\S]*?\*\/|(?<=^|\s)\/\/.*/g, blank);

/** The browser's maps name a file from the project's folder, and the server's from where the chunk is. */
const PROJECT = 'turbopack:///[project]/';
const nameOf = (source, chunk) =>
  source?.startsWith(PROJECT)
    ? source.slice(PROJECT.length)
    : path.relative(ROOT, decodeURIComponent(new URL(source ?? '', chunk).pathname));

/** The pieces of one chunk that come from Studio's own files, in the chunk's order. */
function ownPieces(url, map, starts) {
  const own = (map.sections ?? [{ offset: { line: 0, column: 0 }, map }]).filter((section) =>
    section.map.sources.some((source) => FILES.includes(nameOf(source, url))),
  );
  const pieces = [...piecesOf({ sections: own })]
    .filter(({ source }) => FILES.includes(nameOf(source, url)))
    .map(({ line, column, source, from }) => {
      const file = fileFor(nameOf(source, url));
      return { at: starts[line] + column, file, from: file.starts[from.line] + from.column };
    })
    .sort((a, b) => a.at - b.at);
  // a piece ends where the next one starts, in the chunk and in the file you wrote
  pieces.forEach((piece, i) => (piece.end = pieces[i + 1]?.at ?? piece.at + 1));
  for (const list of Map.groupBy(pieces, (p) => p.file).values()) {
    const starts = [...new Set(list.map((p) => p.from))].sort((a, b) => a - b);
    const after = new Map(starts.map((start, i) => [start, starts[i + 1] ?? start + 1]));
    for (const piece of list) piece.to = after.get(piece.from);
  }
  return pieces;
}

/** Many pages load the same chunk, and its map only has to be read once. */
const chunks = new Map();

export function addBuilt({ url, key, map, lengths, functions }) {
  if (!chunks.has(key)) {
    const starts = startsOf(lengths);
    chunks.set(key, { pieces: ownPieces(url, map(), starts), length: starts.at(-1) + lengths.at(-1) + 1 });
  }
  const { pieces, length } = chunks.get(key);
  if (!pieces.length) return;
  const counts = countsOf(functions, length);
  for (const { at, end, file, from, to } of pieces) {
    if (/[\w$'"`<]/.test(file.text[from])) file.pieces.add(from);
    if (!counts[at]) continue;
    file.ran[from] = 1;
    // what the map leaves out, such as import('./page'), goes with the piece before it if all of that ran
    if (counts.subarray(at, end).every(Boolean)) file.ran.fill(1, from, to);
  }
  for (const { ranges } of functions) {
    const [{ startOffset, endOffset, count }] = ranges;
    const inside = pieces.filter((p) => p.at >= startOffset && p.at < endOffset);
    if (!inside.length) continue;
    const [{ at, file, from }] = inside;
    // One that holds several files is the build's own. So is the one around a file: it starts before the
    // first piece and holds them all. A chunk often has files no page uses, and theirs would look like a gap.
    // Starting early isn't enough: what sets the fields of a class starts early too, and that's yours.
    if (inside.some((p) => p.file !== file)) continue;
    if (startOffset < at && inside.length === pieces.filter((p) => p.file === file).length) continue;
    note(file.functions, from, count > 0);
  }
}

function readAll() {
  const read = (folder) =>
    readdirSync(path.join(COVER, folder)).map((f) =>
      JSON.parse(readFileSync(path.join(COVER, folder, f), 'utf8')),
    );
  for (const record of read('node')) {
    // the list of maps writes [ as %5B, and the list of what ran doesn't
    const maps = new Map(
      Object.entries(record['source-map-cache'] ?? {}).map(([url, known]) => [decodeURI(url), known]),
    );
    for (const { url, functions } of record.result) {
      if (!url.startsWith('file:')) continue;
      const name = path.relative(ROOT, fileURLToPath(url));
      if (FILES.includes(name)) addPlain(name, functions);
      const known = maps.get(decodeURI(url));
      if (name.startsWith('.next/') && known?.data)
        addBuilt({ url, key: `${known.lineLengths} ${url}`, map: () => known.data, lengths: known.lineLengths, functions });
    }
  }
  for (const { result } of read('browser'))
    for (const { url, functions } of result) {
      const at = decodeURI(new URL(url).pathname);
      const file = readdirSync(COVER).map((edition) => path.join(COVER, edition, at)).find(existsSync);
      const source = readFileSync(file, 'utf8');
      const map = source.match(/\/\/# sourceMappingURL=(\S+\.js\.map)\s*$/)?.[1];
      if (!map) continue;
      addBuilt({
        url,
        key: file,
        map: () => JSON.parse(readFileSync(path.join(path.dirname(file), decodeURI(map)), 'utf8')),
        lengths: lengthsOf(source),
        functions,
      });
    }
}

/** A file that only holds types has nothing to run. */
const hasCode = (name) => {
  if (!name.endsWith('.ts')) return true;
  const code = withoutComments(stripTypeScriptTypes(readFileSync(path.join(ROOT, name), 'utf8')));
  return !!code.replace(/export\s*\{\s*\};?|import[^;]*;/g, '').trim();
};

/** Prints what never ran, and gives back whether everything did. */
export function report() {
  readAll();
  const sum = { lines: [0, 0], functions: [0, 0], pieces: [0, 0] };
  const add = (of, all, ran) => {
    sum[of][0] += ran;
    sum[of][1] += all;
  };
  let whole = true;
  for (const name of FILES.toSorted()) {
    if (!files.has(name)) {
      if (!hasCode(name)) continue;
      whole = false;
      const { length } = readFileSync(path.join(ROOT, name), 'utf8').trim().split('\n');
      add('lines', length, 0);
      console.log(`${name}: nothing in it ran`);
      continue;
    }
    const { text, starts, functions, ran } = files.get(name);
    const pieces = new Map([...files.get(name).pieces].map((at) => [at, !!ran[at]]));
    const lineOf = (at) => starts.findLastIndex((s) => s <= at);
    const lines = new Map();
    for (const [at, did] of pieces) {
      const line = lineOf(at);
      lines.set(line, did && lines.get(line) !== false);
    }
    for (const [of, all] of Object.entries({ lines, functions, pieces }))
      add(of, all.size, [...all.values()].filter(Boolean).length);
    const missed = [...pieces].filter(([, did]) => !did).map(([at]) => at);
    const idle = [...functions].filter(([, did]) => !did).map(([at]) => at);
    for (const line of new Set([...missed, ...idle].toSorted((a, b) => a - b).map(lineOf))) {
      whole = false;
      const at = missed.find((m) => lineOf(m) === line) ?? starts[line];
      console.log(`${name}:${line + 1}:${at - starts[line] + 1} never ran: ${text.slice(at).split('\n')[0]}`);
    }
  }
  const files_ = `${files.size} files`;
  const percent = ([did, all]) => `${((did / all) * 100).toFixed(2).replace('.00', '')}% (${did} of ${all})`;
  console.log(`\nCoverage of ${files_}`);
  console.log(`  lines                    ${percent(sum.lines)}`);
  console.log(`  functions                ${percent(sum.functions)}`);
  console.log(`  statements and branches  ${percent(sum.pieces)}`);
  return whole;
}

if (import.meta.main) process.exitCode = report() ? 0 : 1;
