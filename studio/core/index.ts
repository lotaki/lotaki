import type { ComponentType } from 'react';
import type { IconName, Mood } from './icon';
import type { Meaning } from './signs';

/*
 * What a plugin, a connection and an edition are made of. This file and assemble.ts run in plain Node
 * as well, before a build, so they hold no components.
 */

/** One thing a plugin adds. */
export type Item = {
  /** Unique in its point. A page's id is also its address, and one in an app starts with the app's: "signing-in/accounts". */
  id: string;
  /** Lower comes first. Without one it's 0, and then the edition's list decides. */
  order?: number;
  /** The plugin whose item with this id gives way to this one. */
  replaces?: string;
};

/**
 * What a page looks like, for the grey shapes that stand there until it has loaded. An editor has a list on
 * the left and a `grid`, `code`, a `map` or a `form` next to it. The others have a heading, and under it the
 * `rows` of a table, a list and a box that are a `split`, `cards`, or a `deck` like the one in Settings.
 * A split has a field to find something above its list. A `choice` has a row to choose from as well, and a
 * `list` has neither.
 */
export type Shape = 'grid' | 'code' | 'map' | 'form' | 'rows' | 'split' | 'choice' | 'list' | 'cards' | 'deck';

/** Something with a screen. Its code is only fetched when it's shown. */
export type Panel<Props = object> = Item & {
  title: string;
  load: () => Promise<{ default: ComponentType<Props> }>;
};

export type Page = Panel & {
  menu: InMenu;
  /** A right the server has to give you in the tenant. Studio hides the page without it, and the server refuses. */
  right?: string;
  /** The number beside it in the menu. */
  count?: (open: Open) => Promise<number>;
  /** How many things in it wait for you. It's a badge in the menu, and it stays when the menu is folded. */
  waiting?: (open: Open) => Promise<number>;
  /** It shows what the branch has, so it can be different in each one. */
  follows?: true;
  /**
   * It's as tall as the window, and what's in it scrolls by itself. An Editor makes it as wide as there's
   * room too. When only some of its screens are, it's a function of the address after the page.
   */
  fills?: true | ((rest: string[]) => boolean);
  /**
   * The words after its name, when they're always the same. You see them while the page loads, and its
   * `Title` or `Editor` takes them from here.
   */
  lead?: string;
  /** There's a button next to its name, to make a new one. It has its place while the page loads. */
  makes?: true;
  /** Its shape while it loads. Without one it's `rows`. It can depend on the address too. */
  shape?: Shape | ((rest: string[]) => Shape);
};

/** Its group in the menu, and an icon by its name, by what it means, or drawn by you. */
export type InMenu = { group: string; icon: IconName | Meaning | Drawing };

/**
 * A space of its own inside Studio, with its own menu. Its pages are the ones whose id starts with its id and
 * a slash, from any plugin that needs the one it comes from. It's one line in the menu of Studio, which opens
 * the first page you may see, and so does its address.
 */
export type App = Item & {
  title: string;
  menu: InMenu;
  /** A right you need for every page in it, next to the ones a page asks for itself. */
  right?: string;
};

/** An icon of your own, as the d of an SVG path on a 24 by 24 grid. It's drawn as a line. */
export type Drawing = { path: string };

export type Command = Item & {
  title: string;
  right?: string;
  run: (studio: { open: Open; say: Say; goTo: GoTo }) => void | Promise<void>;
};

/** Commands made from what's in another point, such as one for each setting. */
export type Commands = Item & {
  list: (items: <P extends keyof Points>(point: P) => Points[P][]) => Command[];
};

/**
 * Tells you what happened, on screen and to a screen reader. `mood` is for its icon, `done` without one, and
 * `then` is a button after the words, such as Undo.
 */
export type Say = (words: string, mood?: Mood, then?: { name: string; do: () => void }) => void;

/**
 * `page` is the id of a page or an app, or '' for the first one. `rest` is the place inside it, such as
 * ['ticket', '1042']. You stay in the branch you're in unless you name one, and '' is the main one.
 * `replace` changes the address without another step back, for stepping through rows or after a rename.
 */
export type GoTo = (
  page: string,
  rest?: string[],
  how?: { branch?: string; replace?: boolean },
) => void;

/**
 * A scope is drawn twice. The line says what you're in, under the name of the tenant, and the list is where
 * you go somewhere else. `close` puts the list away, with the focus back on its button.
 */
export type ScopeProps = { part: 'line' } | { part: 'list'; close: () => void };

/** What goes into each point. A plugin that opens a point adds it here with `declare module`. */
export interface Points {
  page: Page;
  app: App;
  command: Command;
  commands: Commands;
  /** Something to choose next to the tenant, such as a branch. */
  scope: Panel<ScopeProps>;
  /** On top of every page. It can draw nothing. */
  bar: Panel;
}

/** What screens can ask for, by name. A plugin that needs data adds its service here. */
export interface Services {}

/** Gives you a service, tied to the tenant and the branch you're in. */
export type Open = <K extends keyof Services>(service: K) => Services[K];

export type Plugin = {
  id: string;
  name: string;
  /** One sentence, for the settings page. */
  about: string;
  /** Plugins it can't do without. */
  needs?: string[];
  /** Points it opens for others. They start with its id, as in "tables/panel". */
  points?: Exclude<keyof Points, 'page' | 'app' | 'command' | 'commands' | 'scope' | 'bar'>[];
  adds?: { [P in keyof Points]?: Points[P][] };
  /** You can't turn it off in Settings. */
  required?: boolean;
};

export type Session = {
  /** `rights` are names the server gives. The engine has no list of them yet, so these are ours. */
  tenants: {
    name: string;
    rights: string[];
    /** A few words under its name in the list, such as "8 tables". */
    about?: string;
  }[];
  /** What you may do on the whole server, in whichever tenant you are. */
  rights?: string[];
};

export type Connection = {
  /** One sentence for the foot of the menu, on what you're looking at. */
  about: string;
  session: () => Promise<Session>;
  /**
   * `branch` is '' for the main one. It comes from the address, so it can be anything: refuse one that
   * isn't there, and never answer from the main one in its place.
   */
  open: <K extends keyof Services>(service: K, tenant: string, branch: string) => Services[K];
  /** Runs when something may have changed. Returns a function that stops it. */
  onChange: (run: () => void) => () => void;
};

/** What a connection throws when the server says no. */
export class Refused extends Error {
  name = 'Refused';
}

export type Brand = {
  name: string;
  /** Sheets of cut paper on a 36 by 36 grid, the lowest first. It's also the icon in the browser's tab. */
  mark: [color: string, shape: string][];
  /** For links, the focus ring and whatever is picked, on dark. On light Studio makes it dark enough to read. */
  accent?: string;
};

export type Edition = {
  id: string;
  brand: Brand;
  /** The page you get at the top address. */
  home: string;
  plugins: Plugin[];
  connection: () => Promise<{ default: Connection }>;
  /**
   * What this edition decides for everybody, by the name a browser would keep it under. It goes before what
   * somebody chose, and Settings shows it locked. It holds in this Studio only, so what has to hold for the
   * data is a setting of the server.
   */
  fixed?: {
    'lotaki-studio-theme'?: 'light' | 'dark';
    // the core's other ones stay with whoever uses it. Not everybody can work with things that move
    'lotaki-studio-motion'?: never;
    'lotaki-studio-slim'?: never;
    'lotaki-studio-off'?: never;
    [setting: `lotaki-studio-${string}`]: string | undefined;
  };
};

export const definePlugin = (plugin: Plugin) => plugin;
export const defineEdition = (edition: Edition) => edition;

/** Plain helpers, for what a plugin shares and for a connection. Screens get them from './ui'. */
export { cleaned, num, plural } from './words';
