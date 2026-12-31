import type { ComponentProps, ReactNode } from 'react';
import { createMarkdownRenderer, type MarkdownRenderer } from 'fumadocs-core/content/md';
import { rehypeCode, remarkGfm, remarkHeading, remarkStructure } from 'fumadocs-core/mdx-plugins';
import type { StructuredData } from 'fumadocs-core/mdx-plugins';
import { rehypeToc } from 'fumadocs-core/mdx-plugins/rehype-toc';
import { toJsx } from 'fumadocs-core/utils/hast-to-jsx';
import type { TOCItemType } from 'fumadocs-core/toc';
import { codeThemes } from './code';
import { remarkLotaki, type About } from './remark';
import { missing } from './words';

type Components = ComponentProps<MarkdownRenderer['MarkdownServer']>['components'];

// `[#name]` at the end of a heading is only words
const headings = [remarkHeading, { customId: false }] satisfies [typeof remarkHeading, object];
const reader = createMarkdownRenderer({
  remarkPlugins: [remarkGfm, remarkLotaki, headings, remarkStructure],
});
const writer = createMarkdownRenderer({
  remarkPlugins: [remarkGfm, remarkLotaki, headings],
  rehypePlugins: [
    () => (tree) => void separate(tree),
    // a grammar in a language nobody can colour is still worth reading, and a comment in code is code
    [rehypeCode, { themes: codeThemes, fallbackLanguage: 'text', transformers: [], tab: false }],
    [rehypeToc, { exportToc: { as: 'data' } }],
    () => (tree, file) => void (file.data.shown = [...readable(tree)].join(' ')),
  ],
});

/** What a text says about itself, and what there is to search in it. */
export async function look(text: string) {
  const data: Record<string, unknown> = {};
  await reader.MarkdownServer({ children: { value: text, data } });
  return { ...(data.about as About), structuredData: data.structuredData as StructuredData };
}

type Piece = {
  value?: string;
  tagName?: string;
  properties?: Record<string, unknown>;
  children?: Piece[];
};

/** Takes links out of links, tells a heading it has one, and gives back whether there's one in here. */
function separate(piece: Piece, inside = false): boolean {
  const link = piece.tagName === 'a';
  if (link && inside) piece.tagName = 'span';
  const found = (piece.children ?? []).map((child) => separate(child, inside || link));
  const linked = link || found.includes(true);
  if (linked && /^h\d$/.test(piece.tagName ?? ''))
    piece.properties = { ...piece.properties, 'data-linked': '' };
  return linked;
}

/** What you can read on a page, without what Fumadocs adds for footnotes. */
function* readable({ value, tagName, properties = {}, children = [] }: Piece): Generator<string> {
  if ('dataFootnoteRef' in properties || 'dataFootnoteBackref' in properties) return;
  yield value ?? String(properties.alt ?? '');
  // it's above the code
  if (tagName === 'pre') yield String(properties.title ?? '');
  // the footnotes start with a heading that nobody wrote
  for (const child of children.slice('dataFootnotes' in properties ? 1 : 0)) yield* readable(child);
}

type Heading = Omit<TOCItemType, 'title'> & { title: { children: [] } };

/** The text as a page, the index of its headings, and words that didn't make it. */
export async function show(text: string, components: Components) {
  const data: Record<string, unknown> = {};
  const body: ReactNode = await writer.MarkdownServer({
    children: { value: text, data },
    components,
  });
  const toc = (data.rehypeToc as Heading[]).map(({ title, ...item }) => ({
    ...item,
    // it's in a link already
    title: toJsx(
      { type: 'root', children: title.children },
      { components: { a: 'span', img: ({ src, alt }) => alt || String(src) } },
    ),
  }));
  const { title = '' } = data.about as About;
  return { body, toc, lost: missing(String(data.words), `${title} ${data.shown}`) };
}
