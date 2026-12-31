'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';
import type { Root } from 'fumadocs-core/page-tree';
import { DocsLayout } from 'fumadocs-ui/layouts/docs';
import { SidebarTrigger } from 'fumadocs-ui/layouts/docs/slots/sidebar';
import { FullSearchTrigger, SearchTrigger } from 'fumadocs-ui/layouts/shared/slots/search-trigger';
import { ThemeSwitch } from 'fumadocs-ui/layouts/shared/slots/theme-switch';
import { createContext, useContext, type ReactNode } from 'react';

type Bar = {
  /** Logo and name. */
  brand: ReactNode;
  /** A word on how far along the product is. */
  stage?: string;
  /** The rest of your site. */
  links: [href: string, name: string][];
};
const BarContext = createContext<Bar>({ brand: null, links: [] });

/** The Fumadocs docs layout with Lotaki's bar across the top and its index at the side. */
export function LotakiLayout({
  tree,
  children,
  ...bar
}: Bar & { tree: Root; children: ReactNode }) {
  return (
    <BarContext value={bar}>
      <DocsLayout
        tree={tree}
        tabs={false}
        slots={{ header: TopBar, navTitle: () => null, searchTrigger: false, themeSwitch: false }}
        sidebar={{ collapsible: false, banner: <SiteLinks /> }}
      >
        {children}
      </DocsLayout>
    </BarContext>
  );
}

function TopBar() {
  const { brand, stage, links } = useContext(BarContext);
  return (
    <header id="lotaki-bar">
      <nav aria-label="Main">
        <Link data-brand="" href="/">
          {brand}
        </Link>
        {stage && <span data-stage="">{stage}</span>}
        <SiteLink links={links} />
        <FullSearchTrigger hideIfDisabled />
        {/* the same as an icon, for small screens */}
        <SearchTrigger hideIfDisabled />
        <ThemeSwitch />
        <SidebarTrigger>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4 7h16M4 12h16M4 17h16" />
          </svg>
        </SidebarTrigger>
      </nav>
    </header>
  );
}

/** Where the bar has no room for the site's links, they open the sidebar. */
function SiteLinks() {
  const { links } = useContext(BarContext);
  return (
    <div data-site-links="">
      <SiteLink links={links} />
    </div>
  );
}

function SiteLink({ links }: Pick<Bar, 'links'>) {
  const path = usePathname();
  return links.map(([href, name]) => (
    <Link
      key={href}
      href={href}
      data-site-link=""
      aria-current={path === href ? 'page' : path.startsWith(`${href}/`) ? 'true' : undefined}
    >
      {name}
    </Link>
  ));
}
