import type { Item, Node, Root } from 'fumadocs-core/page-tree';
import type { LoaderPlugin } from 'fumadocs-core/source';

/** A part of the sidebar. */
export type Group = {
  name: string;
  /** What you find in it, for the front page. */
  about: string;
  /** Colour of its squares, and of its sheets of paper on the front page. */
  color: string;
  sheets: string[];
  /** What the front page calls a document that doesn't say which draft it is. */
  label?: string;
  /** File path without its ending, and what the page tells you. */
  pages: [path: string, about: string][];
};

/** Pages that no group mentions end up here, so a new file is never missing from the menu. */
const REST: Omit<Group, 'pages'> = {
  name: 'Also here',
  about: 'Newer documents that have not been sorted yet.',
  color: '#a6a49d',
  sheets: ['#6f6d67', '#8b8981', '#a6a49d'],
};

const withoutEnding = (path: string) => path.replace(/\.(md|mdx|markdown)$/i, '');

/** Every page in its group, in the order you read them. */
export function arrange<P extends { path: string }>(groups: Group[], pages: P[]) {
  const left = pages.toSorted((a, b) => (a.path < b.path ? -1 : 1));
  const take = (path: string) => {
    const at = left.findIndex((page) => withoutEnding(page.path) === path);
    return at < 0 ? [] : left.splice(at, 1);
  };
  const sorted = groups.map((group) => ({
    ...group,
    pages: group.pages.flatMap(([path]) => take(path)),
  }));
  return [...sorted, { ...REST, pages: left }].filter((g) => g.pages.length);
}

/** Puts the pages in groups, tells them what they're about, and gives them their squares. */
export function lotakiDocs(groups: Group[], front: { name: string; url: string }): LoaderPlugin {
  const about = new Map(groups.flatMap((g) => g.pages));
  const paths = new Map<string, string>();
  return {
    name: 'lotaki:docs',
    transformStorage({ storage }) {
      for (const path of storage.getFiles()) {
        const file = storage.read(path);
        if (file?.format === 'page') file.data.description ??= about.get(withoutEnding(path));
      }
    },
    transformPageTree: {
      file(node, path) {
        if (path) paths.set(node.url, path);
        return node;
      },
      root(root: Root) {
        const pages = items(root.children).map((node) => ({
          node,
          path: paths.get(node.url)!,
        }));
        root.children = [
          { type: 'page', name: front.name, url: front.url, icon: <Square /> },
          ...arrange(groups, pages).flatMap((group): Node[] => [
            { type: 'separator', name: group.name },
            ...group.pages.map(({ node }) => ({ ...node, icon: <Square color={group.color} /> })),
          ]),
        ];
        return root;
      },
    },
  };
}

/** Nothing but pages and folders in here, because no meta.json is read. */
const items = (nodes: Node[]): Item[] =>
  nodes.flatMap((n) =>
    n.type === 'folder' ? items(n.index ? [n.index, ...n.children] : n.children) : [n as Item],
  );

export const Square = ({ color }: { color?: string }) => (
  <span data-square="" style={color ? { background: color } : undefined} />
);
