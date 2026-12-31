'use client';

import { useContext, useEffect, useRef, useState } from 'react';
import { appOf } from './assemble';
import { StudioContext } from './context';
import { useOpen, wordsFor } from './data';
import { useGoTo } from './route';

/** Every page and every command from a plugin, in one list you can type in. */
export function Commands({ open, setOpen }: { open: boolean; setOpen: (open: boolean) => void }) {
  const { items, may, pages, say } = useContext(StudioContext);
  const openService = useOpen();
  const goTo = useGoTo();
  const dialog = useRef<HTMLDialogElement>(null);
  const [typed, setTyped] = useState('');

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== 'k' || !(e.metaKey || e.ctrlKey)) return;
      e.preventDefault();
      setOpen(true);
    };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  }, [setOpen]);
  useEffect(() => {
    if (open) dialog.current!.showModal();
    else dialog.current!.close();
    setTyped('');
  }, [open]);

  const apps = items('app');
  const all = [
    ...pages.map((p) => {
      const app = apps.find((a) => a.id === appOf(p.id))?.title;
      // the name of an app finds all of its pages
      const words = app && `${app} ${p.title}`;
      return { key: `page ${p.id}`, title: p.title, words, from: app ?? 'Page', run: () => goTo(p.id) };
    }),
    ...[
      ...items('command'),
      ...items('commands').flatMap(({ from, list }) => list(items).map((c) => ({ ...c, from }))),
    ]
      .filter((c) => may(c.right))
      .map((c) => ({
        key: `command ${c.from.id} ${c.id}`,
        title: c.title,
        words: undefined,
        from: c.from.name,
        run: () => c.run({ open: openService, say, goTo }),
      })),
  ];
  const found = all.filter((c) => (c.words ?? c.title).toLowerCase().includes(typed.trim().toLowerCase()));

  const run = async (command: (typeof all)[number]) => {
    setOpen(false);
    try {
      await command.run();
    } catch (e) {
      say(`${command.title}: ${wordsFor(e)}`, 'error');
    }
  };
  /** The arrows walk through the field and the list. */
  const walk = (e: React.KeyboardEvent) => {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!by) return;
    e.preventDefault();
    const stops = [...dialog.current!.querySelectorAll<HTMLElement>('input, li button')];
    const next = stops.indexOf(document.activeElement as HTMLElement) + by;
    stops[(next + stops.length) % stops.length].focus();
  };

  return (
    <dialog
      ref={dialog}
      className="cmd"
      aria-label="Go to"
      // the browser says this a moment later, and by then you may have opened it again
      onClose={() => !dialog.current!.open && setOpen(false)}
      onKeyDown={walk}
      // a click beside the box lands on the dialog itself
      onClick={(e) => e.target === dialog.current && setOpen(false)}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (found[0]) run(found[0]);
        }}
      >
        <input
          type="search"
          aria-label="A page or a command"
          placeholder="A page or a command"
          autoComplete="off"
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
        />
      </form>
      <ul>
        {found.map((c) => (
          <li key={c.key}>
            <button type="button" onClick={() => run(c)}>
              {c.title}
              <small>{c.from}</small>
            </button>
          </li>
        ))}
      </ul>
      {!found.length && <p>Nothing with those words.</p>}
    </dialog>
  );
}
