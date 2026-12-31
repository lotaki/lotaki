/** As much of a Markdown tree as this needs. */
export type MarkdownNode = {
  type: string;
  value?: string;
  depth?: number;
  url?: string;
  alt?: string | null;
  /** The first word after the ``` of a piece of code, and what comes after it. */
  lang?: string | null;
  meta?: string | null;
  children?: MarkdownNode[];
  /** What a definition or a footnote is called, and what refers to it calls it. */
  identifier?: string;
  /** Where the words of each column of a table stand. */
  align?: (string | null)[];
  data?: { hName?: string; hProperties?: Record<string, string> };
  position?: { start: { offset?: number }; end: { offset?: number } };
};

/**
 * Where a document says where something is: these characters of its text, for this address. A name for an
 * address can be used by links and by pictures.
 */
export type Target = {
  from: number;
  to: number;
  url: string;
  link: boolean;
  picture: boolean;
  /** It has no quotes around it, and other addresses may need them. */
  bare?: boolean;
};

/** What a document says about itself in its text. */
export type About = { title?: string; draft?: string; targets: Target[] };

/*
 * Lets plain Markdown files be docs pages as they are. A file opens with its title and then says how far
 * along it is:
 *
 *   # Using Lotaki
 *
 *   Status: draft 8, 30 December 2026. Planning only.
 *
 * The title goes to the top of the page. The status stays in the text, so search and the Markdown version
 * keep it, and gets marks that theme.css lays out.
 */
export function remarkLotaki() {
  return (tree: MarkdownNode, file: { value: unknown; data: Record<string, unknown> }) => {
    if (depthOf(tree) > DEEPEST) throw new Error(`it's more than ${DEEPEST} levels deep`);
    const source = String(file.value);
    const pictures = new Set(
      [...all(tree)].filter((n) => n.type === 'imageReference').map((n) => n.identifier!),
    );
    const about: About = { targets: [...targetsIn(tree, source, pictures)] };
    const unused = unusedIn(tree);
    replace(tree, withoutHtml(tagsIn(tree)));
    file.data.words = wordsOf(tree);
    const nodes = tree.children!;
    if (nodes[0]?.type === 'heading' && nodes[0].depth === 1)
      about.title = plain(nodes.shift()!).trim() || undefined;
    if (nodes[0]?.type === 'paragraph') about.draft = markStatus(nodes[0]);
    const notes = notesIn(tree);
    replace(tree, (node) => {
      if (unused.has(node)) return [asWritten(node, source)];
      if (node.type === 'footnoteDefinition' && !notes.has(node)) return noteAsText(node, source);
      if (node.type === 'footnoteReference' && !notes.has(node))
        return asWritten(node, source).children!;
      if (node.type === 'heading') plainHeading(node);
      if (node.type === 'table') fullTable(node);
      return [node];
    });
    file.data.about = about;
  };
}

const DRAFT = /^(Status: )(draft \d+)(, )(\d{1,2} \w+ \d{4})(\.\s*|$)/;
const PROTOTYPE = /^(Prototype for piece .+?)(\.\s+)/;

/** Marks the parts of a status, and gives back which draft it is. */
function markStatus(paragraph: MarkdownNode) {
  const text = paragraph.children![0];
  if (text?.type !== 'text') return;
  const draft = DRAFT.exec(text.value!);
  const found = draft ?? PROTOTYPE.exec(text.value!);
  if (!found) return;

  const shown = draft ? [false, true, false, true, false] : [true, false];
  paragraph.data = { hProperties: { 'data-status': '' } };
  paragraph.children!.splice(
    0,
    1,
    ...found.slice(1).map((value, i) => ({
      type: 'text',
      value,
      data: {
        hName: 'span',
        hProperties: { [shown[i] ? 'data-status-part' : 'data-status-hidden']: '' },
      },
    })),
    { type: 'text', value: text.value!.slice(found[0].length) },
  );
  return draft?.[2];
}

const plain = (node: MarkdownNode): string => {
  if (node.type === 'break') return ' ';
  if (node.type.startsWith('image')) return node.alt || (node.url ?? '');
  return node.value ?? node.children?.map(plain).join('') ?? '';
};

/** `pictures` are the names that pictures use for their address. */
function* targetsIn(node: MarkdownNode, source: string, pictures: Set<string>): Generator<Target> {
  for (const child of node.children ?? []) yield* targetsIn(child, source, pictures);
  // an address without [ and ] is a link too, and some of those don't say where they are
  if (!node.position || !(node.url || node.type === 'html')) return;
  const start = (node.children?.at(-1)?.position?.end ?? node.position.start).offset!;
  const written = source.slice(start, node.position.end.offset!);
  if (node.type === 'html') {
    for (const { 0: tag, 1: name, index } of written.matchAll(TAG)) {
      const src = /^img$/i.test(name) && attribute(tag, 'src');
      if (!src) continue;
      const from = start + index + src.at;
      const { value: url, length, bare } = src;
      yield { from, to: from + length, url, link: false, picture: true, bare };
    }
    return;
  }
  // after the words of a link or a picture, or after a name on a line of its own, maybe in a quote
  const before = node.type === 'definition' ? /^\[(?:\\.|[^\\\]])+\]:[\s>]*/g : /\]\(\s*/g;
  for (const { 0: opening, index } of written.matchAll(before)) {
    const [from, to] = addressAt(written, index + opening.length);
    // the words can have something like a link in them too, but then it doesn't end here
    if (!/^>?\s*(\)$|\s["'(][^]*$|$)/.test(written.slice(to))) continue;
    const image = node.type === 'image';
    yield {
      from: start + from,
      to: start + to,
      url: node.url!,
      link: !image,
      picture: image || pictures.has(node.identifier!),
    };
    return;
  }
}

/** From here to the end of an address: the > if it starts with <, or else a space or a ) too many. */
function addressAt(text: string, from: number): [from: number, to: number] {
  const pointed = text[from] === '<';
  let open = 0;
  let to = pointed ? ++from : from;
  for (; to < text.length && (pointed ? text[to] !== '>' : /\S/.test(text[to])); to++) {
    if (text[to] === '\\' && /\S/.test(text[to + 1])) to++;
    else if (text[to] === '(') open++;
    else if (text[to] === ')' && !pointed && !open--) break;
  }
  return [from, to];
}

/** Changes the nodes inside this one, from the bottom up. Each becomes what `change` gives back. */
function replace(
  node: MarkdownNode,
  change: (node: MarkdownNode, parent: MarkdownNode) => MarkdownNode[],
) {
  node.children?.forEach((child) => replace(child, change));
  if (node.children) node.children = node.children.flatMap((child) => change(child, node));
}

function* all(node: MarkdownNode): Generator<MarkdownNode> {
  yield node;
  for (const child of node.children ?? []) yield* all(child);
}

/** Nobody writes a list in a list this often, and a browser or the build could stop at one. */
const DEEPEST = 300;
const depthOf = (node: MarkdownNode): number =>
  1 + (node.children ?? []).reduce((most, child) => Math.max(most, depthOf(child)), 0);

/** What's for the program next to a language. A title is above the code, so only its name goes. */
const FOR_PROGRAM =
  /(?<=^|\s)(lineNumbers(=\d+)?|noCopy)(?![\w="'-])|\btitle=(?=["'])|\{[\d\s,-]*\}/g;

/** Everything somebody wrote in here to be read. */
const wordsOf = (tree: MarkdownNode) =>
  [...all(tree)]
    .flatMap(({ type, alt, value, lang, meta }) => [
      type.startsWith('image') ? alt : value,
      // without a language, the first thing after it ends up in its place
      `${/[="']/.test(lang ?? '') ? lang : ''} ${meta ?? ''}`.replace(FOR_PROGRAM, ''),
    ])
    .join(' ');

/*
 * Some things only show up when something else refers to them, and Fumadocs gives a few words in brackets a
 * meaning of their own. In here they're all words.
 */

const asWritten = ({ position }: MarkdownNode, source: string): MarkdownNode => {
  const value = source.slice(position!.start.offset, position!.end.offset);
  return { type: 'paragraph', children: [{ type: 'text', value }], position };
};

/** The names for an address, like `[here]: ai.md`, that nothing uses. One called // is a comment. */
function unusedIn(tree: MarkdownNode) {
  const nodes = [...all(tree)];
  const used = new Set(
    nodes.filter((n) => /^(link|image)Reference$/.test(n.type)).map((n) => n.identifier!),
  );
  const names = nodes.filter((n) => n.type === 'definition' && n.identifier !== '//');
  // the first one counts when two have the same name
  return new Set(names.filter((n) => !used.delete(n.identifier!)));
}

/** The footnotes you can get to from the text, maybe by way of another one, and what refers to them. */
function notesIn(tree: MarkdownNode) {
  const notes = [...all(tree)].filter((n) => n.type === 'footnoteDefinition');
  // the first one counts when two have the same name
  const byName = new Map(notes.toReversed().map((note) => [note.identifier!, note]));
  const found = new Set<MarkdownNode>();
  const visit = (node: MarkdownNode) => {
    const note = node.type === 'footnoteReference' && byName.get(node.identifier!);
    if (note && !found.has(note)) {
      found.add(note);
      note.children!.forEach(visit);
    }
    if (node.type !== 'footnoteDefinition') node.children?.forEach(visit);
  };
  visit(tree);
  // the others end up in the text, and so does what they refer to
  for (const note of notes) {
    if (found.has(note)) continue;
    if (byName.get(note.identifier!) === note) byName.delete(note.identifier!);
    note.children!.forEach(visit);
  }
  for (const node of all(tree))
    if (node.type === 'footnoteReference' && byName.has(node.identifier!)) found.add(node);
  return found;
}

function noteAsText(note: MarkdownNode, source: string): MarkdownNode[] {
  const name = /^\[\^(?:\\.|[^\\\]])*\]:/.exec(source.slice(note.position!.start.offset))![0];
  return [{ type: 'paragraph', children: [{ type: 'text', value: name }] }, ...note.children!];
}

/** The title is above the text, so what's in the text is a part of it. */
function plainHeading(node: MarkdownNode) {
  node.depth = Math.max(2, node.depth!);
  if (/\[!?toc\]/.test(plain(node))) node.data = { hProperties: { 'data-fd-toc': 'shown' } };
}

/** A row can have more cells than the one at the top, and those need a column. */
function fullTable({ children: rows, align }: MarkdownNode) {
  const [top] = rows!;
  const width = Math.max(...rows!.map((row) => row.children!.length));
  while (top.children!.length < width) top.children!.push({ type: 'tableCell', children: [] });
  while (align!.length < width) align!.push(null);
}

/**
 * HTML does nothing in a document, but its words are words. So the tags go, along with comments. What
 * isn't a tag you'd find in a text stays as it's written, such as the `<String>` of a program. So does one
 * that's never closed, because `<table>` in a sentence is a name for something.
 */
const withoutHtml = (tags: Set<string>) => (child: MarkdownNode, parent: MarkdownNode) => {
  if (child.type !== 'html') return [child];
  const words = [...wordsIn(child, tags)];
  if (!FLOW.test(parent.type)) return words;
  if (/^<hr>$/i.test(child.value!.trim())) return [];
  if (!words.some((word) => word.type === 'image' || word.value?.trim())) return [];
  return [{ type: 'paragraph', children: words, position: child.position }];
};

const FLOW = /^(root|blockquote|listItem|footnoteDefinition)$/;
const INLINE =
  'a|abbr|b|cite|code|del|dfn|em|font|i|ins|kbd|mark|q|s|samp|small|span|strong|sub|sup|u|var';
const BLOCK =
  'blockquote|center|dd|details|div|dl|dt|figcaption|figure|h[1-6]|hr|li|ol|p|picture|pre|source|summary|table|tbody|td|tfoot|th|thead|tr|ul';
const INSIDE = `(?:"[^"]*"|'[^']*'|[^'">])*`;
const TAG = new RegExp(`<!--[^]*?-->|</?(${INLINE}|${BLOCK}|br|img)(?=[\\s/>])${INSIDE}>`, 'gi');

/** Where a tag is: which piece of HTML it's in, and where in there. */
const place = ({ position }: MarkdownNode, index: number) => `${position!.start.offset} ${index}`;

/** The tags of a document that are tags, by their place. */
function tagsIn(tree: MarkdownNode) {
  const tags = new Set<string>();
  const open: { name: string; at: string }[] = [];
  for (const node of all(tree)) {
    if (node.type !== 'html') continue;
    for (const { 0: tag, 1: written = '', index } of node.value!.matchAll(TAG)) {
      const [name, at] = [written.toLowerCase(), place(node, index)];
      // a comment, a new line, and what does nothing without something else in the tag
      if (!name || name === 'br' || (/^(img|source|hr)$/.test(name) && /[\s/]/.test(tag))) {
        tags.add(at);
      } else if (tag[1] !== '/') {
        open.push({ name, at });
      } else {
        const start = open.findLastIndex((o) => o.name === name);
        if (start < 0) continue;
        tags.add(at);
        const [first, ...inside] = open.splice(start);
        tags.add(first.at);
        // these end where the next one starts
        for (const o of inside)
          if (/^(d[dt]|li|p|t[dhr]|tbody|tfoot|thead)$/.test(o.name)) tags.add(o.at);
      }
    }
  }
  return tags;
}

/** The few characters you have to write another way in HTML. */
const WRITTEN: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', nbsp: '\u00a0' };
const read = (words: string) =>
  words.replace(/&(amp|lt|gt|quot|nbsp);/g, (_, name: string) => WRITTEN[name]);

function* wordsIn(html: MarkdownNode, tags: Set<string>): Generator<MarkdownNode> {
  const text = html.value!;
  let at = 0;
  for (const { 0: tag, 1: name = '', index } of text.matchAll(TAG)) {
    if (!tags.has(place(html, index))) continue;
    yield { type: 'text', value: read(text.slice(at, index)) };
    at = index + tag.length;
    if (/^br$/i.test(name)) yield { type: 'break' };
    if (/^img$/i.test(name))
      yield {
        type: 'image',
        url: attribute(tag, 'src')?.value ?? '',
        alt: attribute(tag, 'alt')?.value ?? '',
      };
    // two cells of a table are two words
    if (new RegExp(`^(${BLOCK})$`, 'i').test(name)) yield { type: 'text', value: ' ' };
  }
  yield { type: 'text', value: read(text.slice(at)) };
}

/** What a tag says after a name, and where. It goes from name to name, so the words between quotes are words. */
function attribute(tag: string, name: string) {
  const all = tag.matchAll(/\s([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+)))?/dg);
  const found = [...all].find((one) => one[1].toLowerCase() === name);
  const which = found?.findIndex((value, i) => i > 1 && value !== undefined) ?? -1;
  if (which < 0) return;
  const [from, to] = found!.indices![which]!;
  return { value: read(found![which]), at: from, length: to - from, bare: which === 4 };
}
