'use client';

import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from 'react';
import { Sign } from './icon';
import { num } from './words';
import type { Meaning } from './signs';

export type MenuItem = {
  of?: Meaning;
  /** The color of a choice, in place of an icon. */
  color?: string;
  name: string;
  /** The keys that do the same without the menu. */
  keys?: string;
  count?: number;
  /** An item you tick. The menu stays open, so you can tick more. */
  on?: boolean;
  do: () => void;
};
export type MenuPart = { title?: string; note?: string; items: MenuItem[] };

/** A press or the wheel next to a box, or another size of the window: what it lay next to has moved. */
export function useOutside(box: { current: HTMLElement | null }, then: (e: Event) => void) {
  const latest = useRef(then);
  useEffect(() => {
    latest.current = then;
  });
  useEffect(() => {
    const look = (e: Event) => {
      if (e.target === window || !box.current!.contains(e.target as Node)) latest.current(e);
    };
    const events = ['pointerdown', 'wheel', 'resize'];
    for (const name of events) addEventListener(name, look, { passive: true });
    return () => {
      for (const name of events) removeEventListener(name, look);
    };
  }, [box]);
}

/**
 * What you can do with the thing you right-clicked. It's drawn over everything else and stays inside the
 * window, and the arrows, Home, End and the first letter of a name move through it.
 */
export function Menu({
  label,
  at,
  parts,
  onClose,
}: {
  label: string;
  at: { x: number; y: number };
  parts: MenuPart[];
  /** `back` is when the focus has to go back to where it was. */
  onClose: (back: boolean) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState(at);
  useLayoutEffect(() => {
    const menu = box.current!;
    menu.showPopover();
    const { width, height } = menu.getBoundingClientRect();
    setPlace({
      x: Math.max(8, Math.min(at.x, innerWidth - width - 8)),
      y: Math.max(8, Math.min(at.y, innerHeight - height - 8)),
    });
    menu.querySelector('button')!.focus({ preventScroll: true });
  }, [at]);
  useOutside(box, () => onClose(false));

  const onKey = (e: KeyboardEvent) => {
    // the grid under it listens to the same keys
    e.stopPropagation();
    if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault();
      return onClose(true);
    }
    const all = [...box.current!.querySelectorAll('button')];
    const now = all.indexOf(document.activeElement as HTMLButtonElement);
    const letter = [...all.slice(now + 1), ...all].find((b) =>
      b.querySelector('span')!.textContent!.toLowerCase().startsWith(e.key.toLowerCase()),
    );
    const to = {
      ArrowDown: all[(now + 1) % all.length],
      ArrowUp: all.at(now - 1),
      Home: all[0],
      End: all.at(-1),
    }[e.key];
    if (to) e.preventDefault();
    (to ?? (e.key === ' ' ? undefined : letter))?.focus();
  };

  return (
    <div
      className="mnu"
      popover="manual"
      role="menu"
      aria-label={label}
      ref={box}
      style={{ left: place.x, top: place.y }}
      onKeyDown={onKey}
      onContextMenu={(e) => e.preventDefault()}
    >
      {parts
        .filter((p) => p.items.length || p.note)
        .map(({ title, note, items }, i) => (
          <div key={i} role="group" aria-label={title}>
            {title && <h3>{title}</h3>}
            {note && <p>{note}</p>}
            {items.map((item) => {
              const ticks = item.on !== undefined;
              return (
                <button
                  key={item.name}
                  type="button"
                  role={ticks ? 'menuitemcheckbox' : 'menuitem'}
                  aria-checked={item.on}
                  tabIndex={-1}
                  onPointerMove={(e) => e.currentTarget.focus({ preventScroll: true })}
                  onClick={() => {
                    if (!ticks) onClose(true);
                    item.do();
                  }}
                >
                  {item.of && <Sign of={item.of} />}
                  <span
                    className={item.color ? 'cho' : undefined}
                    style={item.color ? ({ '--c': item.color } as CSSProperties) : undefined}
                  >
                    {item.name}
                  </span>
                  {item.count !== undefined && <small>{num(item.count)}</small>}
                  {item.keys && <kbd>{item.keys}</kbd>}
                  {ticks && <i>{item.on && <Sign of="yes" />}</i>}
                </button>
              );
            })}
          </div>
        ))}
    </div>
  );
}
