import type { Edition, Item, Plugin, Points } from './index';

/** An item, with the plugin it came from. */
export type Placed<T> = T & { from: Plugin };
export type Assembled = {
  /** What's in a point, in order. */
  items: <P extends keyof Points>(point: P) => Placed<Points[P]>[];
  /** The plugins that are off, and why. */
  off: Map<string, string>;
};

const CORE_POINTS = ['page', 'command', 'commands', 'scope', 'bar'];
const ADDRESS = /^[a-z][a-z0-9-]*$/;

type Entry = { item: Item; from: Plugin; place: number };

/** Every item in the edition's order: by plugin, then by place in the plugin. */
function entries(plugins: Plugin[]) {
  const points = new Map<string, Entry[]>();
  let place = 0;
  for (const from of plugins)
    for (const [point, items] of Object.entries(from.adds ?? {}))
      for (const item of items) {
        if (!points.has(point)) points.set(point, []);
        points.get(point)!.push({ item, from, place: place++ });
      }
  return points;
}

const byId = (list: Entry[]) => Map.groupBy(list, (e) => e.item.id);

/** Follows the replacements from the original to the last one. The original keeps its place in the order. */
function winner(same: Entry[]) {
  const first = same.find((e) => !e.item.replaces);
  if (!first) return;
  let last = first;
  const seen = new Set([first]);
  for (;;) {
    const next = same.find((e) => e.item.replaces === last.from.id && !seen.has(e));
    if (!next) break;
    seen.add(next);
    last = next;
  }
  return { ...last, place: first.place, order: last.item.order ?? first.item.order ?? 0 };
}

/** A plugin and everything it needs. */
export function withNeeds(plugins: Plugin[], id: string) {
  const ids = new Set([id]);
  // a set grows while you walk through it, so this reaches the needs of needs too
  for (const each of ids) plugins.find((p) => p.id === each)!.needs?.forEach((n) => ids.add(n));
  return ids;
}

/** Puts an edition together, without the plugins in `turnedOff` and the ones that need them. */
export function assemble({ plugins }: Pick<Edition, 'plugins'>, turnedOff: string[] = []): Assembled {
  const off = new Map<string, string>();
  for (const p of plugins)
    if (turnedOff.includes(p.id) && !p.required) off.set(p.id, 'You turned it off.');
  for (let before = -1; before !== off.size; ) {
    before = off.size;
    for (const p of plugins) {
      const missing = p.needs?.find((id) => off.has(id));
      if (missing && !off.has(p.id))
        off.set(p.id, `It needs ${plugins.find((o) => o.id === missing)!.name}, which is off.`);
    }
  }
  const points = new Map(
    [...entries(plugins.filter((p) => !off.has(p.id)))].map(([point, list]) => [
      point,
      [...byId(list).values()]
        .flatMap((same) => winner(same) ?? [])
        .sort((a, b) => a.order - b.order || a.place - b.place)
        .map(({ item, from }) => ({ ...item, from })),
    ]),
  );
  return {
    items: (point) => (points.get(point) ?? []) as never,
    off,
  };
}

/** Everything that's wrong with an edition, in sentences. A build stops if there's anything here. */
export function problems({ plugins, home }: Pick<Edition, 'plugins' | 'home'>) {
  const found: string[] = [];
  const names = new Set<string>();
  const opened = new Set(CORE_POINTS);
  for (const { id, points = [] } of plugins) {
    if (names.has(id)) found.push(`Two plugins are called "${id}".`);
    names.add(id);
    if (!ADDRESS.test(id))
      found.push(`"${id}" can't be a plugin's id. Use small letters, digits and dashes.`);
    for (const point of points) {
      if (!point.startsWith(`${id}/`))
        found.push(`"${id}" opens "${point}". A plugin's points start with its own id.`);
      opened.add(point);
    }
  }
  for (const { id, needs = [], required } of plugins)
    for (const other of needs) {
      const needed = plugins.find((p) => p.id === other);
      if (!needed) found.push(`"${id}" needs "${other}", which isn't in this edition.`);
      else if (required && !needed.required)
        found.push(`"${id}" is required and needs "${other}", so "${other}" has to be required too.`);
    }

  for (const [point, list] of entries(plugins)) {
    if (!opened.has(point)) {
      for (const from of new Set(list.map((e) => e.from.id)))
        found.push(`"${from}" adds to "${point}", which no plugin in this edition opens.`);
      continue;
    }
    for (const [id, same] of byId(list)) {
      const what = `${point} "${id}"`;
      if (point === 'page' && !ADDRESS.test(id))
        found.push(`The page "${id}" can't be an address. Use small letters, digits and dashes.`);
      // an item takes the place of the one from the plugin it names, so each plugin can be named once
      for (const [target, rivals] of Map.groupBy(same, (e) => e.item.replaces)) {
        const who = rivals.map((e) => `"${e.from.id}"`).join(' and ');
        if (rivals.length > 1)
          found.push(
            target
              ? `${who} both replace the ${what} from "${target}".`
              : `${who} both add the ${what}. If one should win, give it replaces: '...'.`,
          );
        if (target === undefined) continue;
        if (rivals.some((e) => e.from.id === target))
          found.push(`"${target}" replaces its own ${what}.`);
        else if (!same.some((e) => e.from.id === target))
          found.push(`${who} replaces the ${what} from "${target}", which has none.`);
      }
      if (same.every((e) => e.item.replaces) && same.length > 1)
        found.push(`The ${what} is only ever replaced, and no plugin adds it.`);
    }
  }
  if (!(entries(plugins).get('page') ?? []).some((e) => e.item.id === home))
    found.push(`The home page "${home}" isn't in this edition.`);
  return found;
}
