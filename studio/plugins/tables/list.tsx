'use client';

import {
  Badge,
  DeckList,
  flip,
  IconButton,
  names,
  num,
  useFind,
  useInView,
  useStudio,
} from '@lotaki/studio/ui';
import { useRef, type KeyboardEvent } from 'react';
import { KindBadge } from './pieces';
import { KINDS, type Table } from './share';

/** Every table, with the ones you pinned on top. Type to find one, and Enter opens the first. */
export function TableList({
  table,
  tables,
  pinned,
  onPin,
  onPick,
}: {
  table: string;
  tables: Table[];
  pinned: string[];
  onPin: (pinned: string[]) => void;
  onPick: (table: string) => void;
}) {
  const { branch } = useStudio();
  const byName = tables.toSorted((a, b) => a.name.localeCompare(b.name));
  const find = useFind('table-filter', 'Find a table');
  const { typed } = find;
  const box = useRef<HTMLDivElement>(null);
  const list = useInView(table);
  /** Where what you typed is in the name. The kind of table counts too, so "crdt" finds those. */
  const place = ({ name, kind }: Table) => `${name} ${KINDS[kind].tag}`.toLowerCase().indexOf(typed);
  // the ones that start with it come first
  const found = byName.filter((t) => place(t) >= 0).toSorted(
    (a, b) => Number(place(a) > 0) - Number(place(b) > 0),
  );
  const groups: [name: string, tables: Table[]][] = typed
    ? [[`${found.length} found`, found]]
    : [
        ['Pinned', byName.filter((t) => pinned.includes(t.id))],
        ['All the others', byName.filter((t) => !pinned.includes(t.id))],
      ];

  const pick = (id: string) => {
    find.clear();
    onPick(id);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const stops = [...box.current!.querySelectorAll<HTMLElement>('input, li button:first-child')];
    const at = stops.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    e.preventDefault();
    stops[Math.max(0, Math.min(stops.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))].focus();
  };

  return (
    <DeckList
      id="table-list"
      aria-label="Tables"
      ref={box}
      listRef={list}
      onKeyDown={onKey}
      find={{
        ...find.field,
        onEnter: () => {
          if (typed && found[0]) pick(found[0].id);
        },
      }}
    >
      {groups.map(
        ([name, some]) =>
          (some.length > 0 || typed) && (
            <section key={typed ? 'found' : name}>
              <h2 role={typed ? 'status' : undefined}>{name}</h2>
              <ul>
                {some.map(({ id, name, kind, count, changed }) => {
                  const isPinned = pinned.includes(id);
                  return (
                    <li key={id} className={names(id === table && 'on')}>
                      <button
                        type="button"
                        aria-current={id === table || undefined}
                        onClick={() => pick(id)}
                      >
                        <span>{name}</span>
                        {changed && <Badge words={`Changed in ${branch}`} />}
                        <KindBadge kind={kind} />
                        <small>{num(count)}</small>
                      </button>
                      <IconButton
                        of="pin"
                        label={`${isPinned ? 'Unpin' : 'Pin'} ${name}`}
                        tip={isPinned ? 'Unpin' : 'Pin to the top'}
                        className={isPinned ? 'on' : ''}
                        onClick={() => onPin(flip(pinned, id))}
                      />
                    </li>
                  );
                })}
              </ul>
            </section>
          ),
      )}
    </DeckList>
  );
}
