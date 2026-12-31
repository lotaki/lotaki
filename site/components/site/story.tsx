'use client';

import Link from 'next/link';
import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';
import { Relief } from './paper/relief';
import type { Picture } from './paper/types';

const Publish = createContext<(id: string, picture: Picture) => void>(null!);
const NOTHING: Picture = { sheets: [], view: { seed: 1 } };

/** Chapters with an index beside them. The relief under the index turns into the chapter you're in. */
export function Story({
  label,
  items,
  children,
}: {
  label: string;
  items: [id: string, name: string][];
  children: ReactNode;
}) {
  const [pictures, setPictures] = useState<Record<string, Picture>>({});
  const [current, setCurrent] = useState(items[0][0]);
  const [publish] = useState(
    () => (id: string, picture: Picture) => setPictures((all) => ({ ...all, [id]: picture })),
  );
  const ids = items.map(([id]) => id).join();

  useEffect(() => {
    let frame = 0;
    const look = () => {
      frame = 0;
      const chapters = ids.split(',').map((id) => document.getElementById(id));
      // on the way to another page this can still run once after the chapters are gone
      if (chapters.includes(null)) return;
      const passed = chapters.filter((c) => c!.getBoundingClientRect().top < innerHeight * 0.42);
      setCurrent((passed.pop() ?? chapters[0])!.id);
    };
    const soon = () => {
      frame ||= requestAnimationFrame(look);
    };
    look();
    addEventListener('scroll', soon, { passive: true });
    addEventListener('resize', soon);
    return () => {
      cancelAnimationFrame(frame);
      removeEventListener('scroll', soon);
      removeEventListener('resize', soon);
    };
  }, [ids]);

  const picture = pictures[current] ?? NOTHING;
  return (
    <div className="story">
      <div className="sd">
        <nav className="idx" aria-label={label}>
          {items.map(([id, name]) => (
            <Link key={id} href={`#${id}`} aria-current={id === current ? 'true' : undefined}>
              {name}
            </Link>
          ))}
        </nav>
        <Relief picture={picture} />
        <p className="cn">{picture.caption}</p>
      </div>
      <div>
        <Publish value={publish}>{children}</Publish>
      </div>
    </div>
  );
}

/** One chapter. Small screens have no index, so there the relief sits under the heading. */
export function Chapter({
  id,
  title,
  picture,
  children,
}: {
  id: string;
  title: ReactNode;
  picture: Picture;
  children: ReactNode;
}) {
  const publish = useContext(Publish);
  useEffect(() => publish(id, picture), [publish, id, picture]);
  return (
    <section className="ch" id={id} tabIndex={-1}>
      <h2>{title}</h2>
      <div className="mc">
        <Relief picture={picture} />
        <p className="cn">{picture.caption}</p>
      </div>
      {children}
    </section>
  );
}
