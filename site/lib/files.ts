import { createHash } from 'node:crypto';
import { readdir, readFile, realpath, stat } from 'node:fs/promises';
import { extname, join } from 'node:path';

/**
 * Every file in a folder and in the ones below it, by its path from there. Hidden ones aren't in it. A
 * folder that can't be opened is, with a / at the end. It follows links, and stops at one that leads
 * back up.
 */
export async function filesIn(folder: string, above: string[] = []): Promise<string[]> {
  const here = await realpath(folder).catch(() => folder);
  if (above.includes(here)) return [];
  const names = await readdir(here).catch(() => undefined);
  if (!names) return [''];
  const shown = names.filter((name) => !/^(\.|node_modules$)/.test(name));
  const lists = await Promise.all(
    shown.map(async (name) => {
      const path = join(here, name);
      if (!(await stat(path).catch(() => undefined))?.isDirectory()) return [name];
      return (await filesIn(path, [...above, here])).map((file) => `${name}/${file}`);
    }),
  );
  return lists.flat().sort();
}

/** What's in a file, or nothing if you can't have it. */
export async function contentOf(path: string) {
  try {
    // anything else could keep you waiting for ever
    return (await stat(path)).isFile() ? await readFile(path) : undefined;
  } catch {
    return undefined;
  }
}

/** Pieces of documents that a tool puts together are in a folder called tools, next to it. */
export const isDocument = (file: string) =>
  /\.(md|mdx|markdown)$/i.test(file) && !/(^|\/)tools\//.test(file);

/**
 * The part of the address that stands for each document. It's the name of the file, without what would
 * mean something else in an address, and no two of them are the same.
 */
export function slugsFor(files: string[]) {
  const taken = new Set<string>();
  return files.map((file) => {
    let parts = file
      .replace(/\.\w+$/, '')
      .split('/')
      // `ai.md`, `ai.rsc` and the like mean something to Next.js or to this site, and `0.11` doesn't
      .map((part) => part.replace(/[^\p{L}\p{N}\p{M}._-]+|\.(?=\p{L})/gu, '-'))
      .map((part) => (encodeURI(part).length > 120 ? shorter(part, part) : part));
    // `/docs` is the list of documents, and Next.js takes `/docs/index` for the same thing
    while (/^index$/i.test(parts.at(-1) ?? '')) parts.pop();
    // the build makes a file with this name, and there's an end to how long that can be
    if (encodeURI(parts.join('/')).length > 400) parts = [shorter(parts.at(-1)!, file)];
    if (!parts.length) parts.push('overview');
    const name = parts.pop()!;
    let own = name;
    for (let n = 2; taken.has([...parts, own].join('/').toLowerCase()); n++) own = `${name}-${n}`;
    taken.add([...parts, own].join('/').toLowerCase());
    return [...parts, own].map(encodeURI);
  });
}

/** The start of a name, and a mark that tells it from others that start the same. */
function shorter(name: string, whole: string) {
  let start = '';
  for (const letter of name) {
    if (encodeURI(start + letter).length > 80) break;
    start += letter;
  }
  return `${start}-${createHash('sha256').update(whole).digest('hex').slice(0, 8)}`;
}

/** The pictures a browser can show, and what each kind is called. */
const PICTURES: Record<string, string> = {
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.svg': 'image/svg+xml',
};
const kindOf = (file: string) => PICTURES[extname(file).toLowerCase()];

/** What the site calls a picture. Its own name can have anything in it, and this can't. */
export const nameFor = (file: string) =>
  createHash('sha256').update(file).digest('hex').slice(0, 20) + extname(file).toLowerCase();

/** The pictures in a folder that can be opened, by what the site calls them. */
export async function picturesIn(folder: string) {
  const pictures = new Map<
    string,
    { file: string; type: string; bytes: Uint8Array<ArrayBuffer> }
  >();
  for (const file of (await filesIn(folder)).filter(kindOf)) {
    const bytes = await contentOf(join(folder, file));
    if (bytes)
      pictures.set(nameFor(file), { file, type: kindOf(file), bytes: new Uint8Array(bytes) });
  }
  return pictures;
}

/** What a link to a picture means as a path. One that nobody can read stays as it was written. */
export function pathIn(url: string) {
  const [path] = url.split(/[?#]/);
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
}
