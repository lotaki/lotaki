import { keep, recall } from '@lotaki/studio/ui';
import type { Table } from './share';

/** The tables you keep on top of the list, in this browser. Until you choose, it's the ones that are linked most. */
const nameFor = (tenant: string) => `lotaki-studio-pins ${tenant}`;
export const writePins = (tenant: string, pins: string[]) => keep(nameFor(tenant), pins.join(' '));
export function readPins(tenant: string, tables: Table[]) {
  const kept = recall(nameFor(tenant));
  if (kept !== null) return kept.split(' ');
  const links = tables.flatMap((t) => t.columns.flatMap((c) => c.to ?? []));
  const count = ({ id }: Table) => links.filter((to) => to === id).length;
  return tables
    .toSorted((a, b) => count(b) - count(a))
    .slice(0, 5)
    .map((t) => t.id);
}
