import type { Agent } from '@lotaki/studio/plugins/agents/share';
import { MAIN } from '@lotaki/studio/plugins/branches/share';
import { isFor, LIMITS, newIn, whyTaken, type PlanStep, type SchemaEdit } from '@lotaki/studio/plugins/schema/share';
import type { Column } from '@lotaki/studio/plugins/tables/share';
import { num } from '@lotaki/studio';
import { namesOf, type Kept } from './space';
import { inUse, type Place, type World } from './world';

/** The agents that need a column. */
export const usersOf = (table: string, id: string, agents: Agent[]) =>
  agents.filter((a) => a.writes.includes(`${table}.${id}`) || (id !== 'key' && a.reads.includes(table)));

const titleOf = ({ kind, table, ...edit }: SchemaEdit, name: string) => {
  if (kind === 'limit') return `${LIMITS[(edit as { id: string }).id].name} on ${table}`;
  if (kind === 'seal') return `Mark ${name} as personal`;
  return kind === 'unique' ? `Make ${name} unique` : `${kind === 'add' ? 'Add' : 'Drop'} ${name}`;
};

/**
 * The steps of what a branch does to the schema, the way `lotaki migrate` shows them before anything happens. They're about the
 * rows of a place that has the change already. `other` is where it goes, as it is now.
 */
export function planOf(world: World, place: Place, { schema: edits, own }: Pick<Kept, 'schema' | 'own'>, other: Place): PlanStep[] {
  const tables = place.tables();
  const theirs = other.tables();
  const where = other.name ?? MAIN;
  const news = newIn(other.view.schema, edits);
  return edits.map((edit): PlanStep => {
    const { table } = edit;
    const shape = theirs.find((t) => t.id === table)!;
    const there = shape.columns;
    const rows = place.rows(table);
    const count = num(rows.length);
    const name = `${table}.${edit.kind === 'add' ? edit.field.id : edit.id}`;
    // the same change was made on the other side as well. The rows of the branch can still be in the way of a unique one
    const same = !news.includes(edit) && `${where} has the same change already, so nothing happens there.`;
    if (same && edit.kind !== 'unique') return { edit, title: titleOf(edit, name), effect: same, tone: 'fine' };
    if (edit.kind !== 'add' && edit.kind !== 'limit') {
      const isIt = (c: Column) => c.id === edit.id && isFor(edit, c);
      if (!there.some(isIt) && !edits.some((e) => e.kind === 'add' && e.table === table && isIt(e.field))) {
        const [why, title] = [
          there.some((c) => c.id === edit.id)
            ? `${where} has another ${name} now, and this was for the one before it`
            : `${where} has no ${name} any more`,
          titleOf(edit, name),
        ];
        return edit.kind === 'drop'
          ? { edit, title, effect: `${why}, so nothing is left to drop.`, tone: 'fine' }
          : { edit, title, effect: `${why}. Take this back.`, tone: 'stuck' };
      }
    }
    switch (edit.kind) {
      case 'add': {
        if (whyTaken(shape, edit.field.id)) {
          const why = there.some((c) => c.id === edit.field.id)
            ? `${where} got a ${name} of its own since, and it isn't the same.`
            : `${where} had a ${name} and dropped it, so that name is used up.`;
          const goes = own.some((c) => c.table === table && c.field === edit.field.id);
          return {
            edit,
            title: titleOf(edit, name),
            effect: `${why} Take this one back and give it another name.${goes ? ' What this branch wrote in it goes with it.' : ''}`,
            tone: 'stuck',
          };
        }
        return {
          edit,
          title: titleOf(edit, name),
          effect: `Empty in the ${count} rows that are there. None of them is written again.`,
          tone: 'fine',
        };
      }
      case 'drop': {
        const writers = inUse(world).filter((a) => a.writes.includes(name)).map((a) => a.name);
        const title = titleOf(edit, name);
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
          title: titleOf(edit, name),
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
          title: titleOf(edit, name),
          ...(twice.length
            ? {
                effect: `In there more than once: ${twice.slice(0, 3).join(', ')}${more}. Change those first.`,
                tone: 'stuck',
              }
            : { effect: same || `Looked through ${count} rows, and no value is there twice.`, tone: 'fine' }),
        };
      }
      default:
        return {
          edit,
          title: titleOf(edit, name),
          effect: 'While this goes in, the old and the new rules both have to say yes.',
          tone: 'fine',
        };
    }
  });
}
