import type { Agent } from '@lotaki/studio/plugins/agents/share';
import { LIMITS, type PlanStep, type SchemaEdit } from '@lotaki/studio/plugins/schema/share';
import { num } from '@lotaki/studio';
import { namesOf } from './space';
import { inUse, type Place, type World } from './world';

/** The agents that need a column. */
export const usersOf = (table: string, id: string, agents: Agent[]) =>
  agents.filter((a) => a.writes.includes(`${table}.${id}`) || (id !== 'key' && a.reads.includes(table)));

/**
 * The steps of a change, the way `lotaki migrate` shows them before anything happens. They're about the
 * rows of a place that has the change already.
 */
export function planOf(world: World, place: Place, edits: SchemaEdit[]): PlanStep[] {
  const tables = place.tables();
  return edits.map((edit): PlanStep => {
    const { table } = edit;
    const rows = place.rows(table);
    const count = num(rows.length);
    const name = `${table}.${edit.kind === 'add' ? edit.field.id : edit.id}`;
    switch (edit.kind) {
      case 'add':
        return {
          edit,
          title: `Add ${name}`,
          effect: `Empty in the ${count} rows that are there. None of them is written again.`,
          tone: 'fine',
        };
      case 'drop': {
        const writers = inUse(world).filter((a) => a.writes.includes(name)).map((a) => a.name);
        const title = `Drop ${name}`;
        return writers.length
          ? {
              edit,
              title,
              effect: `An agent still writes it: ${writers.join(', ')}. Take it off that list first.`,
              tone: 'stuck',
            }
          : { edit, title, effect: `Loses what's in it in ${count} rows.`, tone: 'loses' };
      }
      case 'seal':
        return {
          edit,
          title: `Mark ${name} as personal`,
          effect: `Seals it in ${count} rows, and its type changes to Guarded. Code that reads it won't compile until it handles a hidden value.`,
          tone: 'fine',
        };
      case 'unique': {
        // someone may have dropped it on the other side
        const links = namesOf(tables).fieldOf(table, edit.id);
        const db = namesOf(tables, links.to ? { [links.to]: place.rows(links.to) } : {});
        const seen = new Map<string, number>();
        for (const row of rows) {
          const value = String(row[edit.id] ?? '');
          if (value) seen.set(value, (seen.get(value) ?? 0) + 1);
        }
        const twice = [...seen].filter(([, n]) => n > 1).map(([v]) => db.shown(table, links, v));
        const more = twice.length > 3 ? ` and ${twice.length - 3} more` : '';
        return {
          edit,
          title: `Make ${name} unique`,
          ...(twice.length
            ? {
                effect: `In there more than once: ${twice.slice(0, 3).join(', ')}${more}. Change those first.`,
                tone: 'stuck',
              }
            : { effect: `Looked through ${count} rows, and no value is there twice.`, tone: 'fine' }),
        };
      }
      default:
        return {
          edit,
          title: `${LIMITS[edit.id].name} on ${table}`,
          effect: 'While this goes in, the old and the new rules both have to say yes.',
          tone: 'fine',
        };
    }
  });
}
