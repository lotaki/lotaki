'use client';

import { useEffect, useState } from 'react';

type Tip = { words: string; x: number; y: number; side: 'above' | 'below' | 'right' };
const WAIT = 350;

/**
 * The name of a button that only has an icon, when you point at it or reach it with the keyboard. There's
 * one for all of Studio, outside everything that scrolls, so nothing cuts it off. Screen readers get the
 * name from the button.
 */
export function Tips() {
  const [tip, setTip] = useState<Tip | null>(null);
  useEffect(() => {
    let timer = 0;
    let on: Element | null = null;
    const hide = () => {
      clearTimeout(timer);
      on = null;
      setTip(null);
    };
    const show = (e: Event, wait: number) => {
      const button = (e.target as Element).closest?.<HTMLElement>('[data-tip]') ?? null;
      if (button === on) return;
      hide();
      on = button;
      if (!button) return;
      timer = window.setTimeout(() => {
        if (!button.isConnected) return hide();
        const { left, right, width, top, bottom, height } = button.getBoundingClientRect();
        const words = button.dataset.tip!;
        // next to the sidebar, where above would cover the button before it
        if (button.closest('[data-tips=right]') && right < innerWidth / 2)
          return setTip({ words, x: right + 8, y: top + height / 2, side: 'right' });
        const side = top < 60 ? 'below' : 'above';
        const y = side === 'below' ? bottom + 6 : top - 6;
        // it stays inside the window next to an edge
        const half = Math.min(words.length * 4 + 14, 130);
        const x = Math.max(half + 6, Math.min(innerWidth - half - 6, left + width / 2));
        setTip({ words, x, y, side });
      }, wait);
    };
    const point = (e: PointerEvent) => e.pointerType !== 'touch' && show(e, WAIT);
    const focus = (e: FocusEvent) =>
      (e.target as Element).matches(':focus-visible') ? show(e, 0) : hide();
    const key = (e: KeyboardEvent) => e.key === 'Escape' && hide();
    const listeners = [
      ['pointerover', point],
      ['focusin', focus],
      ['focusout', hide],
      ['pointerdown', hide],
      ['keydown', key],
      ['scroll', hide],
    ] as const;
    // before anything can stop them, and for boxes that scroll by themselves too
    for (const [type, run] of listeners) document.addEventListener(type, run as EventListener, true);
    return () => {
      clearTimeout(timer);
      for (const [type, run] of listeners)
        document.removeEventListener(type, run as EventListener, true);
    };
  }, []);
  if (!tip) return null;
  return (
    <span
      className={`tip ${tip.side}`}
      style={{ left: tip.x, top: tip.y }}
      aria-hidden="true"
    >
      {tip.words}
    </span>
  );
}
