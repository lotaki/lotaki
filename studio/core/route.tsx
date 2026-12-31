'use client';

import Link from 'next/link';
import { usePathname, useRouter } from 'next/navigation';
import { useCallback, useContext, useEffect, useSyncExternalStore, type ComponentProps } from 'react';
import { isAt } from './assemble';
import { StudioContext } from './context';
import type { GoTo } from './index';

/*
 * An address is /tables/#Acme@new-pricing/ticket/1042: the page, the tenant, the branch, and the place
 * inside the page. A page in an app has the app before it, as in /signing-in/accounts/#Acme. Without an @ it's the main branch, and an @ in a name is written %40. Pages are files,
 * so they're known when Studio is built. The part after # is only ever seen by the browser, so tenants
 * and row keys don't end up in a server's logs.
 */

const listeners = new Set<() => void>();
const changed = () => listeners.forEach((l) => l());

function subscribe(listener: () => void) {
  listeners.add(listener);
  addEventListener('popstate', listener);
  addEventListener('hashchange', listener);
  return () => {
    listeners.delete(listener);
    removeEventListener('popstate', listener);
    removeEventListener('hashchange', listener);
  };
}

const decode = (part: string) => {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
};
const read = (hash: string) => {
  const [scope, ...rest] = hash.split('/');
  // before decoding, because an @ that's part of a name looks the same after it
  const [tenant, ...branch] = scope.split('@');
  return { tenant: decode(tenant), branch: decode(branch.join('@')), rest: rest.map(decode) };
};
/** The page at an address, such as 'tables' or 'signing-in/accounts'. */
const pageAt = (path: string) => path.split('/').filter(Boolean).join('/');

/** Where you are. This and everything else about an address only runs once you're connected, in a browser. */
export function usePlace() {
  const path = usePathname();
  const hash = useSyncExternalStore(subscribe, () => location.hash.slice(1), () => '');
  // Next.js changes the address after it has drawn the new page
  useEffect(changed, [path]);
  return { page: pageAt(path), ...read(hash) };
}

/**
 * An address you type yourself is a step Next.js knows nothing about, and going back to it later would
 * change the address and not the page. So it's told, in the way Studio writes an address: a % that means
 * nothing would take the whole app down in there.
 */
export function useTyped() {
  const router = useRouter();
  useEffect(() => {
    const tell = () => {
      if (history.state) return;
      const { tenant, branch, rest } = read(location.hash.slice(1));
      router.replace(addressOf(pageAt(location.pathname), tenant, branch, rest));
    };
    addEventListener('hashchange', tell);
    return () => removeEventListener('hashchange', tell);
  }, [router]);
}

const addressOf = (page: string, tenant: string, branch: string, rest: string[] = []) => {
  const scope = [tenant, branch].map(encodeURIComponent).join(branch && '@');
  return `/${page && `${page}/`}#${[scope, ...rest.map(encodeURIComponent)].join('/')}`;
};

/** Goes somewhere in the tenant you're in, or to the main branch of `tenant`. */
export function useTravel() {
  const router = useRouter();
  const { tenant: here, branch: now } = useContext(StudioContext);
  return useCallback(
    (page: string, rest?: string[], how: Parameters<GoTo>[2] & { tenant?: string } = {}) => {
      const { tenant = here, branch = tenant === here ? now : '', replace } = how;
      const to = addressOf(page, tenant, branch, rest);
      if (to === location.pathname + location.hash) return;
      if (!to.startsWith(`${location.pathname}#`)) return replace ? router.replace(to) : router.push(to);
      if (replace) history.replaceState(null, '', to);
      else history.pushState(null, '', to);
      changed();
    },
    [router, here, now],
  );
}
/** What a plugin gets. Only the menu goes to another tenant. */
export const useGoTo = (): GoTo => useTravel();

/** The place inside the page, such as ['ticket', '1042']. */
export const useRest = () => useContext(StudioContext).rest;

/** Whether there's something for you at this address. The one of an app opens its first page. */
export const leads = (pages: { id: string }[], to: string) => pages.some(isAt(to));

/** A link to a page or an app of any plugin. If that page isn't there for you, it's only words. */
export function Go({
  page,
  rest,
  branch: to,
  onClick,
  ...props
}: { page: string; rest?: string[]; branch?: string } & Omit<ComponentProps<'a'>, 'href'>) {
  const { tenant, branch, pages } = useContext(StudioContext);
  const goTo = useGoTo();
  if (!leads(pages, page)) return <span className={props.className}>{props.children}</span>;
  return (
    <Link
      {...props}
      href={addressOf(page, tenant, to ?? branch, rest)}
      onClick={(e) => {
        onClick?.(e);
        if (e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        goTo(page, rest, { branch: to });
      }}
    />
  );
}
