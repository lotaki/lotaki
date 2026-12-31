import type { SchemaEdit, SchemaView } from './share';

export type SchemaService = {
  /** The schema the way the branch you're in has it. */
  read: () => Promise<SchemaView>;
  /** Everything this branch changes in the schema, in the place of what it did before. */
  change: (own: SchemaEdit[]) => Promise<void>;
  /** You know that a change loses data. */
  agree: (agreed: boolean) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    schema: SchemaService;
  }
}
