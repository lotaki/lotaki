'use client';

import Link from 'next/link';
import { useMemo, useState, type ReactNode } from 'react';
import { Relief, useMotion } from '@/components/site/paper/relief';
import { toggleMotion } from '@/components/site/paper/stage';
import { MAX_SHEETS } from '@/components/site/paper/draw';
import type { Picture } from '@/components/site/paper/types';
import type { Group } from './plugin';

export type Shelf = Omit<Group, 'pages'> & {
  pages: { url: string; title: string; about?: string; draft?: string; date?: string }[];
};

/**
 * The first page of the docs. The relief has one sheet of paper for each document, in the colours of
 * its group, and the sheet of the one you point at lifts off the pile.
 */
export function LotakiFront({
  title,
  lead,
  shelves,
  children,
}: {
  title: string;
  lead: string;
  shelves: Shelf[];
  children?: ReactNode;
}) {
  const [pointed, setPointed] = useState<string>();
  const motion = useMotion();
  const picture = useMemo<Picture>(() => {
    const sheets = shelves.flatMap((s) =>
      s.pages.map((page, i) => ({ id: page.url, c: s.sheets[i % s.sheets.length] })),
    );
    // there's an end to what the relief can draw, and the documents after that do without a sheet
    sheets.splice(MAX_SHEETS);
    const at = sheets.findIndex((s) => s.id === pointed);
    return {
      view: (w) =>
        w > 620
          ? { x: 0.52, rx: 0.5, ry: 0.46, seed: 23, scale: 1.1 }
          : { x: 0.5, rx: 0.48, ry: 0.46, seed: 23 },
      sheets: sheets.map((s, i) => ({
        ...s,
        t: 0.04 + (0.8 * i) / Math.max(1, sheets.length - 1),
        ...(i === at && { lift: 1, y: 0.05 }),
      })),
    };
  }, [shelves, pointed]);

  return (
    <>
      <div data-front-head="">
        <h1>
          {title} <span>{lead}</span>
        </h1>
        <div data-relief="">
          <Relief picture={picture} />
          <button type="button" onClick={toggleMotion}>
            {motion ? 'Pause motion' : 'Play motion'}
          </button>
        </div>
      </div>
      {shelves.map((shelf) => (
        <section key={shelf.name} data-shelf="">
          <div>
            <h2>{shelf.name}</h2>
            <p>{shelf.about}</p>
          </div>
          <ul>
            {shelf.pages.map((page) => (
              <li key={page.url}>
                <Link
                  href={page.url}
                  onPointerEnter={() => setPointed(page.url)}
                  onPointerLeave={() => setPointed(undefined)}
                  onFocus={() => setPointed(page.url)}
                  onBlur={() => setPointed(undefined)}
                >
                  <span data-square="" style={{ background: shelf.color }} />
                  <b>{page.title}</b>
                  <span>{page.about}</span>
                  <small>{page.draft ?? shelf.label}</small>
                </Link>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {children}
    </>
  );
}
