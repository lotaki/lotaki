'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { useEffect, useRef, type CSSProperties } from 'react';
import { githubUrl } from '@/lib/shared';
import { Icon, Mark } from './icon';
import { PLATFORM_PAGES } from './pages';
import { SkipLink } from './shell';

const TOP_LINKS: [href: string, name: string][] = [
  ['/agents', 'Agents'],
  ['/plan', 'Roadmap'],
  ['/docs', 'Docs'],
];

export function Nav() {
  const path = usePathname();
  const menu = useRef<HTMLDetailsElement>(null);
  const platform = useRef<HTMLDetailsElement>(null);
  const closeTimer = useRef<number | null>(null);
  const hoverAt = useRef(0);
  const current = (href: string) => (href === path ? 'page' : undefined);
  const onPlatform = PLATFORM_PAGES.some(([href]) => href === path);

  const clearClose = () => {
    if (closeTimer.current !== null) {
      window.clearTimeout(closeTimer.current);
      closeTimer.current = null;
    }
  };
  const closePlatform = () => {
    clearClose();
    hoverAt.current = 0;
    if (platform.current) platform.current.open = false;
  };

  useEffect(() => {
    if (menu.current) menu.current.open = false;
    closePlatform();
  }, [path]);
  useEffect(() => {
    const outside = (e: MouseEvent) => {
      if (menu.current && !menu.current.contains(e.target as Node)) menu.current.open = false;
      if (platform.current && !platform.current.contains(e.target as Node)) closePlatform();
    };
    document.addEventListener('click', outside);
    return () => {
      document.removeEventListener('click', outside);
      clearClose();
    };
  }, []);

  return (
    <header className="bar">
      <SkipLink />
      <nav className="in" aria-label="Main">
        <Link className="logo" href="/">
          <Mark />
          Lotaki
        </Link>
        <span className="now">Rust database</span>
        <details
          className="dd"
          ref={platform}
          onPointerEnter={(e) => {
            if (e.pointerType !== 'mouse') return;
            clearClose();
            if (platform.current && !platform.current.open) {
              platform.current.open = true;
              hoverAt.current = Date.now();
            }
          }}
          onPointerLeave={(e) => {
            if (e.pointerType !== 'mouse') return;
            clearClose();
            closeTimer.current = window.setTimeout(closePlatform, 140);
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Escape' || !platform.current?.open) return;
            closePlatform();
            platform.current.querySelector('summary')?.focus();
          }}
          onBlur={(e) => {
            if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) closePlatform();
          }}
        >
          <summary
            aria-current={onPlatform ? 'true' : undefined}
            onClick={(e) => {
              if (platform.current?.open && Date.now() - hoverAt.current < 400) {
                e.preventDefault();
                hoverAt.current = 0;
              }
            }}
          >
            Platform
            <Icon name="chevron-right" />
          </summary>
          <div className="dd-panel">
            <div className="dd-grid">
              {PLATFORM_PAGES.map(([href, name, about, tag, color]) => (
                <Link
                  key={href}
                  href={href}
                  aria-current={current(href)}
                  style={{ '--c': color } as CSSProperties}
                  onClick={closePlatform}
                >
                  <span className="dd-hd">
                    <span className="dd-sq" aria-hidden="true" />
                    <b>{name}</b>
                    <em>{tag}</em>
                  </span>
                  <small>{about}</small>
                </Link>
              ))}
            </div>
            <div className="dd-ft">
              <span>Embedded or server · Apache 2.0</span>
              <Link href="/docs/dx" onClick={closePlatform}>
                Quickstart
                <Icon name="chevron-right" />
              </Link>
            </div>
          </div>
        </details>
        {TOP_LINKS.map(([href, name]) => (
          <Link key={href} className="x" href={href} aria-current={current(href)}>
            {name}
          </Link>
        ))}
        <a className="gh" href={githubUrl} aria-label="Lotaki on GitHub">
          <Icon name="github" />
          <span className="gt">GitHub</span>
        </a>
        <Link className="btn go pl" href="/docs/dx">
          Get started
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
            {[...PLATFORM_PAGES.map(([href, name]) => [href, name] as const), ...TOP_LINKS].map(
              ([href, name]) => (
                <Link
                  key={href}
                  href={href}
                  aria-current={current(href)}
                  onClick={() => (menu.current!.open = false)}
                >
                  {name}
                </Link>
              ),
            )}
          </div>
        </details>
      </nav>
    </header>
  );
}
