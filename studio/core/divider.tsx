'use client';

import { useRef, useState, type KeyboardEvent } from 'react';
import { keep, recall } from './kept';
import { names } from './words';

/** A size you choose, kept in this browser under a name. */
export function useKeptSize(name: string, start: number) {
  const [size, setSize] = useState(() => Number(recall(name)) || start);
  const set = (to: number) => {
    keep(name, String(to));
    setSize(to);
  };
  return [size, set] as const;
}

/** How far you have to pull before it moves, so a click is still a click. */
const LOOSE = 4;

/**
 * The line between two parts of a screen, which you can take hold of. It's one pixel wide and stands on
 * whole pixels, so it meets the lines around it. The arrows move it too, with Shift in bigger steps.
 */
export function Divider({
  label,
  value,
  onChange,
  start,
  range: [min, max],
  rest,
  grows = 1,
  across,
  folded = false,
  onFold,
}: {
  label: string;
  /** How wide or high the part is that it's the edge of. */
  value: number;
  onChange: (to: number) => void;
  /** Where a double click brings it back to. */
  start: number;
  range: [min: number, max: number];
  /** What the part on the other side needs at least. */
  rest: number;
  /** -1 when the part is on the right of it, or below it. */
  grows?: 1 | -1;
  /** It lies between a part on top and one below. */
  across?: boolean;
  folded?: boolean;
  onFold?: (folded: boolean) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const held = useRef<{ from: number; value: number; moved: boolean }>(null);
  /** Where on the line you hold it, for the size next to it. */
  const [tag, setTag] = useState<number | null>(null);
  const most = () => {
    const { clientWidth, clientHeight } = box.current!.parentElement!;
    return Math.max(min, Math.min(max, (across ? clientHeight : clientWidth) - rest - 1));
  };
  const now = () => (folded ? 0 : Math.min(value, most()));
  const move = (to: number) => {
    // pulled most of the way shut, it's out of the way
    if (onFold && to < min * 0.6) {
      // and it comes back as wide as it was before you took hold of it
      if (held.current?.value) onChange(held.current.value);
      return onFold(true);
    }
    if (folded) onFold!(false);
    onChange(Math.round(Math.max(min, Math.min(most(), to))));
  };
  const onKey = (e: KeyboardEvent) => {
    const by = (e.shiftKey ? 64 : 16) * grows;
    const [less, more] = across ? ['ArrowUp', 'ArrowDown'] : ['ArrowLeft', 'ArrowRight'];
    const step = {
      [less]: () => move(Math.max(min, now() - by)),
      [more]: () => move(Math.max(min, now() + by)),
      Home: () => move(min),
      End: () => move(max),
      ...(onFold && { Enter: () => onFold(true) }),
    }[e.key];
    if (!step) return;
    e.preventDefault();
    // a folded one comes back as wide as it was
    if (folded) onFold!(false);
    else step();
  };
  const place = (e: { clientX: number; clientY: number }) => (across ? e.clientY : e.clientX);
  return (
    <div
      ref={box}
      role="separator"
      tabIndex={0}
      aria-label={label}
      aria-orientation={across ? 'horizontal' : 'vertical'}
      aria-valuenow={folded ? 0 : value}
      aria-valuemin={onFold ? 0 : min}
      aria-valuemax={max}
      className={names('dv', across && 'ac', folded && 'shut', tag !== null && 'held')}
      onKeyDown={onKey}
      // with something selected, the browser would drag that along and take the line out of your hand
      onDragStart={(e) => e.preventDefault()}
      onDoubleClick={() => {
        onFold?.(false);
        onChange(start);
      }}
      onPointerDown={(e) => {
        if (e.button) return;
        held.current = { from: place(e), value: now(), moved: false };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const by = held.current ? place(e) - held.current.from : 0;
        if (!held.current || (!held.current.moved && Math.abs(by) < LOOSE)) return;
        held.current.moved = true;
        const { left, top } = e.currentTarget.getBoundingClientRect();
        setTag(across ? e.clientX - left : e.clientY - top);
        move(held.current.value + by * grows);
      }}
      onLostPointerCapture={() => {
        // a click opens one that's folded
        if (folded && !held.current!.moved) onFold!(false);
        held.current = null;
        setTag(null);
      }}
    >
      {tag !== null && (
        <span aria-hidden="true" style={across ? { left: tag } : { top: tag }}>
          {folded ? 'Folded' : `${value} px`}
        </span>
      )}
    </div>
  );
}
