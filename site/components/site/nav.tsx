'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { useEffect, useRef } from 'react';
import { githubUrl } from '@/lib/shared';
import { Icon, Mark } from './icon';
import { PAGES } from './pages';
import { SkipLink } from './shell';

export function Nav() {
  const path = usePathname();
  const menu = useRef<HTMLDetailsElement>(null);
  const current = (href: string) => (href === path ? 'page' : undefined);

  useEffect(() => {
    if (menu.current) menu.current.open = false;
  }, [path]);
  useEffect(() => {
    const outside = (e: MouseEvent) => {
      if (menu.current && !menu.current.contains(e.target as Node)) menu.current.open = false;
    };
    document.addEventListener('click', outside);
    return () => document.removeEventListener('click', outside);
  }, []);

  return (
    <header className="bar">
      <SkipLink />
      <nav className="in" aria-label="Main">
        <Link className="logo" href="/">
          <Mark />
          Lotaki
        </Link>
        <span className="now">In development</span>
        {PAGES.map(([href, name]) => (
          <Link key={href} className="x" href={href} aria-current={current(href)}>
            {name}
          </Link>
        ))}
        <a className="gh" href={githubUrl} aria-label="xraph on GitHub">
          <Icon name="github" />
          <span className="gt">GitHub</span>
        </a>
        <Link className="btn go pl" href="/plan" aria-current={current('/plan')}>
          See the plan
        </Link>
        <details
          className="mn"
          ref={menu}
          onKeyDown={(e) => {
            if (e.key !== 'Escape' || !menu.current?.open) return;
            menu.current.open = false;
            menu.current.querySelector('summary')?.focus();
          }}
          onBlur={(e) => {
            if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget))
              e.currentTarget.open = false;
          }}
        >
          <summary aria-label="Menu">
            <Icon name="menu" />
          </summary>
          <div>
            {[...PAGES, ['/plan', 'The plan']].map(([href, name]) => (
              <Link
                key={href}
                href={href}
                aria-current={current(href)}
                onClick={() => (menu.current!.open = false)}
              >
                {name}
              </Link>
            ))}
          </div>
        </details>
      </nav>
    </header>
  );
}
