/** What you can do with a row, and the word for it in a sentence. */
export const VERBS = { read: 'see', insert: 'add', update: 'change', delete: 'delete' } as const;
export type Verb = keyof typeof VERBS;
export const ALL_VERBS = Object.keys(VERBS) as Verb[];
/** Over a table that says what somebody may do, a line for each table of yours. */
export const MATRIX = ['Table', 'See', 'Add', 'Change', 'Delete'];

/** A role with this name is made on this page, and it opens a form. */
export const NEW = 'new';

/** One row and everything that belongs to it, such as a customer with their invoices. */
export type Place = { table: string; key: string; name: string };
/** A role somebody has. */
export type Held = {
  id: number;
  role: string;
  /** Everywhere in the tenant without one. */
  at?: Place;
  /** The last day it counts, such as "2026-12-31". */
  until?: string;
  /** Who gave it. */
  by: string;
  /** The team it comes from, when it isn't theirs directly. */
  through?: string;
};
export type Who = {
  id: string;
  name: string;
  kind: 'person' | 'team' | 'service';
  about: string;
  /** The teams it's in. */
  teams: string[];
  /** Somebody who works for whoever runs the server, and not for the tenant. */
  outside?: boolean;
  held: Held[];
};
export type Role = {
  id: string;
  about: string;
  /** In your schema, made by whoever runs the server for all tenants, or made here. */
  from: 'schema' | 'global' | 'custom';
  includes?: string[];
  /** Permissions such as "invoice.read", without the ones of the roles it includes. */
  may: string[];
  /** The roles that somebody who has this one may give to others. */
  gives?: string[];
};
/** A table, and what an administrator of the tenant can open in it with a role. */
export type Opens = { id: string; name: string; verbs: Verb[] };
export type People = { today: string; whos: Who[]; roles: Role[]; tables: Opens[] };

export type Question = { who: string; verb: Verb; table: string; /** Any row, without one. */ key?: string };
export type Answer = {
  /** `some` is for some rows and not for others, and `depends` on something nobody knows yet. */
  is: 'yes' | 'no' | 'some' | 'depends';
  words: string;
  /** What decided it, one after the other. */
  because: { ok: boolean; words: string; code?: string }[];
  /** Everybody else who can. */
  others: { id: string; name: string }[];
};
/** What somebody may do in a table: in every row, or in some. */
export type Reach = { table: string; name: string; verbs: Partial<Record<Verb, 'all' | 'some'>> };
/** What a change to a role does to somebody, as permissions. */
export type Effect = { who: string; name: string; gains: string[]; loses: string[] };

/** The roles that count when you have `id`, with the ones it includes. */
export function rolesIn(roles: Role[], id: string): Role[] {
  const role = roles.find((r) => r.id === id);
  return role ? [role, ...(role.includes ?? []).flatMap((i) => rolesIn(roles, i))] : [];
}
/** Everything a role may, with what comes from the ones it includes. */
export const mayOf = (roles: Role[], id: string) => new Set(rolesIn(roles, id).flatMap((r) => r.may));

/** The day `days` after another one. */
export const dayAfter = (day: string, days: number) =>
  new Date(Date.parse(day) + days * 86_400_000).toISOString().slice(0, 10);
export const dayName = (day: string) =>
  new Date(day).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', timeZone: 'UTC' });

/** Names in a sentence: "Jo, Sam and 3 more". */
export function listed(names: string[], most = 3) {
  const shown = names.length > most ? [...names.slice(0, most - 1), `${names.length - most + 1} more`] : names;
  return shown.length < 2 ? shown.join('') : `${shown.slice(0, -1).join(', ')} and ${shown.at(-1)}`;
}
