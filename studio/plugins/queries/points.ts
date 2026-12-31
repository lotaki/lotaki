import type { Table } from '@lotaki/studio/plugins/tables/share';
import type { QueryAnswer, QueryChange, Saved, SavedQuery } from './share';

/** A query and what goes in it. */
export type Asked = { text: string; params: Record<string, string> };
export type QueriesService = {
  /** The saved ones, and the tables you can ask about. */
  list: () => Promise<{ queries: SavedQuery[]; tables: Table[] }>;
  /** One with the same name goes. */
  save: (query: Saved) => Promise<void>;
  remove: (name: string) => Promise<void>;
  /** Runs it. An update writes nothing yet, and tells you what it would do. */
  run: (asked: Asked) => Promise<QueryAnswer>;
  /** Writes what an update does, if that's still exactly what you saw. */
  write: (query: Saved, seen: QueryChange[]) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    queries: QueriesService;
  }
}
