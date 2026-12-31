import { useState } from 'react';

/** What you typed and haven't saved, by the name of what it's for. One of these is made for each kind of thing. */
export function draftsOf<Draft>() {
  type Drafts = Record<string, Draft>;
  // nothing in it but what you put there, or one called constructor would seem to have a draft
  const none = (): Drafts => Object.create(null);
  /** For each tenant. They stay while Studio is open, so you can go and look something up. */
  const drafts = new Map<string, Drafts>();
  return function useDrafts(tenant: string) {
    const [mine, setMine] = useState(() => drafts.get(tenant) ?? none());
    const set = (id: string, draft: Draft | undefined) => {
      const next = Object.assign(none(), drafts.get(tenant));
      if (draft) next[id] = draft;
      else delete next[id];
      drafts.set(tenant, next);
      setMine(next);
    };
    /** One that's saved now. If you went on typing while it was on its way, that goes on under `name`. */
    const drop = (id: string, saved: Draft | undefined, name = id) => {
      const now = drafts.get(tenant)?.[id];
      set(id, undefined);
      if (now !== saved) set(name, now);
    };
    return [mine, set, drop] as const;
  };
}
