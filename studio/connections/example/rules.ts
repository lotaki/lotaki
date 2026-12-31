import type { Rule } from '@lotaki/studio/plugins/schema/share';

const VERBS = ['read', 'insert', 'update', 'delete'];
/** Who may do what in the example. The name of a role is one the schema has. */
const RULES: Record<string, Record<string, string>> = {
  ticket: { read: 'Everyone in support', insert: 'Anyone who writes in', delete: 'Nobody' },
  customer: { delete: 'An admin' },
  invoice: { insert: 'Only billing', update: 'Only billing', delete: 'Nobody' },
  payment: { insert: 'Only billing', update: 'Only billing', delete: 'Nobody' },
  refund: { insert: 'An admin', update: 'An admin', delete: 'Nobody' },
  login: { read: 'An admin', insert: 'Only the app', update: 'Nobody', delete: 'Nobody' },
  webhook_call: { read: 'An admin', insert: 'Only the app', update: 'Nobody', delete: 'Nobody' },
  plan: { insert: 'Nobody', update: 'Nobody', delete: 'Nobody' },
};
export const rulesOf = (table: string): Rule[] =>
  VERBS.map((verb) => {
    const who = RULES[table]?.[verb] ?? 'Everyone in support';
    return { verb, who, code: who === 'Nobody' ? '' : `allow ${verb.padEnd(6)} when can(${verb})` };
  });
