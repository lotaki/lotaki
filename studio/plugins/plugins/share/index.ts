/** `watching` looks and does nothing yet, and `missing` was used here before and isn't in this build. */
export type Health = 'fine' | 'behind' | 'watching' | 'stopped' | 'missing';

/** Something a plugin said it has when it was installed. The core refuses whatever isn't on the list. */
export type Part = {
  /** The place it plugs into, such as "Before every save". */
  at: string;
  what: string;
  /** What it's called in code. */
  names?: string[];
  /** Worth a second look, because it goes past what the person asking may do. */
  strong?: boolean;
};
/** A right the core only gives to a plugin you named. */
export type Grant = { name: string; about: string };
export type PluginSetting = { id: string; name: string; about: string; options: string[]; value: number };
export type Happened = { when: string; what: string; bad?: boolean };

/** A plugin of the database. Studio's own plugins are something else, see Settings. */
export type EnginePlugin = {
  id: string;
  about: string;
  /** What it does, in a sentence or two. */
  does: string;
  version: string;
  /** The version of what it keeps on disk. */
  data: number;
  /** It ships with Lotaki, or it's one you added to your build. */
  from: 'box' | 'added';
  crate: string;
  /** Other plugins it can't do without. */
  needs: string[];
  health: Health;
  /** What's going on, in a few words. */
  note: string;
  parts: Part[];
  grants: Grant[];
  settings: PluginSetting[];
  log: Happened[];
};

/** The parts of a plugin's page. The first one is what you get without one in the address. */
export const VIEWS = { about: 'Overview', may: 'What it may do', settings: 'Settings', log: 'Activity' };
export type ViewId = keyof typeof VIEWS;
export const VIEW_IDS = Object.keys(VIEWS) as ViewId[];

/** The address of the page that says how to add one. */
export const ADD = 'add';
/** The command for the next build of your server. The name is only what a crate can be called. */
export const buildWith = (crate: string) => `lotaki build --with ${crate || '<crate>'}`;
