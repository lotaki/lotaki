import type { Item, Panel } from '@lotaki/studio';
import type { Kind, Provider, Value } from './share';

/**
 * Who a section changes things for: you, in this browser, everybody in the tenant, or every tenant on the
 * server. The last one is only there for whoever has the right for the server, see OPERATOR.
 */
export type Group = 'you' | 'tenant' | 'server';

export type Section = Item & {
  title: string;
  about: string;
  group: Group;
  /** A screen of its own under its settings, for what isn't a list of them. */
  load?: Panel['load'];
};

/** One setting. It's only data, and gets its search, its place on Cmd K, its undo and its lock from this. */
export type Setting = Item & {
  /** The id of its section. */
  in: string;
  title: string;
  about: string;
  kind: Kind;
  /** What to ask before a change that can't be undone that easily, or nothing for the other changes. */
  asks?: (from: string, to: string) => { why: string; yes: string } | false;
  /** The right you need to change it. The server decides, and Studio only locks it. */
  right?: string;
  /**
   * The name this browser keeps it under, for one of yours. '' is what it is until you choose. Without this
   * the server has it.
   */
  keeps?: string;
};

export type SettingsService = {
  /** The value of every setting in this tenant, by id. */
  list: () => Promise<Record<string, Value>>;
  /** Changes one. null puts the default back. */
  set: (id: string, to: string | null) => Promise<void>;
  /** What the whole server has. It takes the right for the server. */
  server: () => Promise<Server>;
  /** Gives a provider of models another key. Nobody can read one, so there's no way to ask for it. */
  setKey: (provider: string, key: string) => Promise<void>;
};
export type Server = {
  /** The value of every setting in the group of the server, by id. */
  values: Record<string, Value>;
  providers: Provider[];
  /** The version of Lotaki that runs. */
  version: string;
};

declare module '@lotaki/studio' {
  interface Services {
    settings: SettingsService;
  }
  interface Points {
    'settings/section': Section;
    'settings/setting': Setting;
    /** Something this browser keeps, in words. It's every name that starts with one of these. */
    'settings/kept': Item & { title: string; starts: string[] };
  }
}
