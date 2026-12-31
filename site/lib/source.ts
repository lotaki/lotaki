import { join, posix } from 'node:path';
import { cache } from 'react';
import { dynamicLoader, llms, type DynamicSource, type VirtualFile } from 'fumadocs-core/source';
import type { StructuredData } from 'fumadocs-core/mdx-plugins';
import { look } from '@/themes/lotaki/markdown';
import { arrange, lotakiDocs } from '@/themes/lotaki/plugin';
import type { Target } from '@/themes/lotaki/remark';
import { settingsOf, type Settings } from '@/themes/lotaki/settings';
import { GROUPS } from './docs';
import { contentOf, filesIn, isDocument, nameFor, pathIn, picturesIn, slugsFor } from './files';
import { docsRoute } from './shared';

/*
 * The design documents, read from where they're written while the site makes a page. The build knows
 * nothing about them, so no file in there can stop it.
 */
const DOCS = join(process.env.SITE_FOLDER!, '../docs');
const PUBLIC = join(process.env.SITE_FOLDER!, 'public');

type Data = Settings & {
  /** The whole file, and the part of it after the settings. */
  source: string;
  text: string;
  targets: Target[];
  structuredData: StructuredData;
  /** Why it can't be a page like the others. */
  problem?: string;
};
type Kinds = { pageData: Data; metaData: object };
type Document = VirtualFile<Kinds>;

/** The ones from last time. Fumadocs starts over when one of them isn't the same object any more. */
const known = new Map<string, { source: string; document: Promise<Document> }>();

async function documents() {
  const files = (await filesIn(DOCS)).filter(isDocument);
  const slugs = slugsFor(files);
  const all = await Promise.all(
    files.map(async (file, i) => {
      const bytes = await contentOf(join(DOCS, file));
      if (!bytes) return [];
      const source = new TextDecoder().decode(bytes);
      const key = `${file} ${slugs[i].join('/')}`;
      if (known.get(key)?.source !== source)
        known.set(key, { source, document: documentFrom(file, slugs[i], source) });
      return known.get(key)!.document;
    }),
  );
  return all.flat();
}

async function documentFrom(file: string, slugs: string[], source: string): Promise<Document> {
  const { settings, text } = settingsOf(source);
  // one that's too much for the reader is no reason for the others to be gone
  const {
    title = settings.title,
    draft = settings.draft,
    ...found
  } = await look(text).catch((error: Error) => ({
    problem: error.message,
    targets: [],
    structuredData: { headings: [], contents: [{ heading: undefined, content: text }] },
    title: undefined,
    draft: undefined,
  }));
  const data = { ...settings, ...found, title, draft, source, text };
  // Fumadocs takes this for the end of a folder's name
  return { type: 'page', path: file.replaceAll('\\', '%5C'), slugs, data };
}

const files: DynamicSource<Kinds> = { files: documents, cache: 'custom' };
const sources = dynamicLoader(files, {
  baseUrl: docsRoute,
  plugins: [lotakiDocs(GROUPS, { name: 'All documents', url: docsRoute })],
});
export const getSource = sources.get;
export type Page = typeof sources.$inferPage;

/** Every document in its group, in reading order. */
export const getShelves = async () => arrange(GROUPS, (await getSource()).getPages());

/** The document a link in another one leads to, and the address of the part it means. */
export function follow({ source }: Around, from: Page, href: string) {
  if (!/^[^/#][^:]*$/.test(href)) return;
  // `ai.md` means the same as `./ai.md`, and Fumadocs only looks up the second
  const file = href.startsWith('.') ? href : `./${href}`;
  const found = source.getPageByHref(file, { dir: posix.dirname(from.path) });
  return found && { page: found.page, url: source.resolveHref(file, from) };
}

/** Documents and folders that nobody gets to see, because they can't be opened. */
export async function leftOut() {
  const pages = new Set((await getSource()).getPages().map((page) => page.path));
  return (await filesIn(DOCS)).filter(
    (file) =>
      /(^|\/)$/.test(file) || (isDocument(file) && !pages.has(file.replaceAll('\\', '%5C'))),
  );
}

/** The documents' pictures, which the site hands out itself. */
export const getPictures = cache(() => picturesIn(DOCS));
const getPublic = cache(() => filesIn(PUBLIC));

/** What's around a document: the others, and the pictures it can have. */
export type Around = {
  source: Awaited<ReturnType<typeof getSource>>;
  pictures: typeof getPictures;
  inPublic: typeof getPublic;
};
export const getAround = async (): Promise<Around> => ({
  source: await getSource(),
  pictures: getPictures,
  inPublic: getPublic,
});

/** The address of a picture in a document, or nothing if it isn't there. */
export async function pictureIn(around: Around, from: Page, src: string) {
  if (/^((https?:)?\/\/|data:)/i.test(src)) return src;
  const path = pathIn(src);
  // on a Mac `Photo.png` opens photo.png, and on most hosts it doesn't, so this goes by the list
  if (path.startsWith('/'))
    return (await around.inPublic()).includes(path.slice(1)) ? src : undefined;
  const name = nameFor(posix.join(posix.dirname(from.path), path));
  return (await around.pictures()).has(name) ? `/pictures/${name}` : undefined;
}

/** Reads it when somebody asks, and only the first time. */
function once<T>(read: () => Promise<T>) {
  let answer: Promise<T> | undefined;
  return () => (answer ??= read());
}

/*
 * React only remembers what it read while it makes a page, and these files aren't pages. So everything they
 * need is read once for each request, and a page knows what it was read with.
 */
const arounds = new WeakMap<Page, Around>();
async function forFiles() {
  const around = { ...(await getAround()), pictures: once(getPictures), inPublic: once(getPublic) };
  for (const page of around.source.getPages()) arounds.set(page, around);
  return around.source;
}

/** The file as it is, with links and pictures that also work from another address. */
export const docsLlms = llms(forFiles, {
  async renderPage(page) {
    const { source, text, targets } = page.data;
    const around = arounds.get(page)!;
    const before = source.length - text.length;
    let [all, at] = ['', 0];
    for (const { from, to, url, link, picture, bare } of targets.toSorted(
      (a, b) => a.from - b.from,
    )) {
      const there =
        (picture && (await pictureIn(around, page, url))) ||
        (link && follow(around, page, url)?.url.replace(/(?=[?#]|$)/, '.md'));
      if (!there || there === url) continue;
      const safe = there.replace(/[ ()<>"']/g, (c) => `%${c.charCodeAt(0).toString(16)}`);
      all += source.slice(at, before + from) + (bare ? `"${safe}"` : safe);
      at = before + to;
    }
    return all + source.slice(at);
  },
});
