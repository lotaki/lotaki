'use client';

import { useLayoutEffect, useRef, type ComponentPropsWithRef } from 'react';

const EDGES = ['up', 'down', 'left', 'right'];

/**
 * A box that scrolls without a scrollbar: an edge fades when there's more to see past it. `className`
 * and `style` are for the box, and the rest goes to the part that scrolls. It fades to --fade.
 */
export function Scroll({
  className,
  style,
  ref,
  children,
  ...rest
}: Omit<ComponentPropsWithRef<'div'>, 'ref'> & { ref?: { current: HTMLDivElement | null } }) {
  const own = useRef<HTMLDivElement>(null);
  const inner = ref ?? own;
  const look = useRef<() => void>(null);
  const watch = useRef<ResizeObserver>(null);

  useLayoutEffect(() => {
    const box = inner.current!;
    look.current = () => {
      const down = box.scrollHeight - box.clientHeight - box.scrollTop;
      const right = box.scrollWidth - box.clientWidth - box.scrollLeft;
      const past = [box.scrollTop, down, box.scrollLeft, right];
      box.parentElement!.dataset.more = EDGES.filter((_, i) => past[i] > 1).join(' ');
    };
    const now = () => look.current!();
    watch.current = new ResizeObserver(now);
    watch.current.observe(box);
    box.addEventListener('scroll', now, { passive: true });
    return () => {
      watch.current!.disconnect();
      box.removeEventListener('scroll', now);
    };
  }, [inner]);
  // what's in it can change with every render, and grow on its own after that
  useLayoutEffect(() => {
    for (const child of inner.current!.children) watch.current!.observe(child);
    look.current!();
  });

  return (
    <div className={className ? `sbx ${className}` : 'sbx'} style={style}>
      <div ref={inner} {...rest}>
        {children}
      </div>
    </div>
  );
}

/**
 * For a list in a box: what's open in it moves into view when something else opens. It stays there when
 * the box gets another size, unless you scrolled away from it. `mark` finds it in the list.
 */
export function useInView<T extends HTMLElement = HTMLDivElement>(open: unknown, mark = '[aria-current]') {
  const list = useRef<T>(null);
  useLayoutEffect(() => {
    const box = list.current!;
    /** How far the box has to scroll. */
    const away = () => {
      const one = box.querySelector(mark)?.getBoundingClientRect();
      const { top, bottom, height } = box.getBoundingClientRect();
      return one && (one.top < top || one.bottom > bottom) ? one.top - top - height / 2 : 0;
    };
    let seen = true;
    const look = () => {
      seen = !away();
    };
    const move = () => {
      // the page itself stays where it is
      if (seen) box.scrollTop += away();
    };
    move();
    const size = new ResizeObserver(move);
    size.observe(box);
    box.addEventListener('scroll', look, { passive: true });
    return () => {
      size.disconnect();
      box.removeEventListener('scroll', look);
    };
  }, [open, mark]);
  return list;
}
