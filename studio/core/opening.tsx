'use client';

import { useSyncExternalStore } from 'react';
import { appOf, isAt } from './assemble';
import { Mark } from './icon';
import type { Edition } from './index';
import { useMotion } from './motion';
import { useFolded } from './rail';
import { usePlace } from './route';
import { Bar, PageShape } from './shimmer';
import { useSize } from './size';
import { names } from './words';

/** How many pages the groups of the menu have, more or less. The server hasn't said yet which are yours. */
const MENU = [3, 5, 3, 4];

/** A page in the menu: its icon and its name. */
const Entry = ({ at }: { at: number }) => (
  <div className="shi">
    <Bar px={17} high={17} />
    <Bar at={at} />
  </div>
);

const never = () => () => {};

/** Studio before it knows who you are: the menu and the page you asked for, both on their way. */
export function Opening({ edition: { brand, home, plugins } }: { edition: Edition }) {
  const place = usePlace();
  const isStill = !useMotion();
  const size = useSize();
  const folded = useFolded();
  // between a phone and a big window there's only room for the icons
  const slim = size === 'middle' || (size === 'wide' && folded);
  const pages = plugins.flatMap((p) => p.adds?.page ?? []);
  // an address without a page of its own gets the first one, and one that leads nowhere is told so later
  const page = pages.find(isAt(place.page || home)) ?? pages[0];
  // an app has a menu of its own, and that one is known
  const app = appOf(page.id);
  const inApp = pages.filter((p) => app && appOf(p.id) === app).map((p) => p.menu.group);
  const menu = app ? [...new Set(inApp)].map((group) => inApp.filter((g) => g === group).length) : MENU;
  // which shape it has can depend on what the address opens, and the first drawing doesn't know that
  const asks = typeof page.shape === 'function';
  const isFirst = useSyncExternalStore(never, () => false, () => true);
  const fills = typeof page.fills === 'function' ? page.fills(place.rest) : page.fills;
  return (
    <div
      className={names('app-shell opn', slim && 'slim', isStill && 'still', fills && 'fills')}
      data-asks={(isFirst && asks) || undefined}
      // core/first.ts was here before
      suppressHydrationWarning
    >
      <div className="rail">
        <div className="rh">
          <span className="logo">
            <Mark sheets={brand.mark} />
            <span>{brand.name}</span>
          </span>
        </div>
        <div className="rn" aria-hidden="true">
          <div className="scp">
            <span className="shf">
              <Bar px={20} high={20} />
              <Bar px={84} />
            </span>
          </div>
          <Entry at={1} />
          {app && (
            <div className="apn">
              <Entry at={1} />
              <p>
                <Bar px={17} high={17} />
                <Bar px={52} />
              </p>
            </div>
          )}
          <nav>
            {menu.map((many, i) => (
              <section key={i}>
                <h2>
                  <Bar px={52} />
                </h2>
                {Array.from({ length: many }, (_, j) => (
                  <Entry key={j} at={i * 3 + j} />
                ))}
              </section>
            ))}
          </nav>
        </div>
        {/* the bar at the bottom of a phone */}
        <div className="dock" />
      </div>
      <main className="stage" id="main">
        <div className="vw">
          <noscript>Studio needs JavaScript.</noscript>
          <PageShape page={page} rest={place.rest} />
        </div>
      </main>
    </div>
  );
}
