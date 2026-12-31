'use client';

import { useEffect, useRef } from 'react';
import * as stage from './stage';
import { solid, type Picture, type Sheet } from './types';

type Props = {
  picture: Picture;
  className?: string;
  /** The sheet under the pointer, or null when there's none. */
  onPoint?: (sheet: Sheet['id'] | null) => void;
  /** The sheet you clicked or tapped. */
  onPick?: (sheet: Sheet['id']) => void;
};

/**
 * A relief of cut paper. It's decoration, so the words next to it have to say the same thing, and what
 * you can do by touching it has to be possible without it too.
 */
export function Relief({ picture, className, onPoint, onPick }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const relief = useRef<stage.Relief | null>(null);
  /** Goes up with every move, so an answer that comes late is dropped. */
  const asked = useRef(0);

  useEffect(() => {
    const r = stage.add(canvas.current!);
    relief.current = r;
    return () => {
      asked.current++;
      stage.remove(r);
    };
  }, []);
  useEffect(() => stage.show(relief.current!, picture), [picture]);

  const find = async (
    e: { clientX: number; clientY: number },
    use: (sheet: Sheet['id'] | null) => void,
  ) => {
    const turn = ++asked.current;
    const sheet = await stage.sheetAt(relief.current!, e.clientX, e.clientY);
    if (turn === asked.current) use(sheet);
  };

  return (
    <canvas
      ref={canvas}
      className={className}
      data-sheets={solid(picture.sheets)}
      aria-hidden="true"
      onPointerMove={onPoint && ((e) => void (e.pointerType !== 'touch' && find(e, onPoint)))}
      onPointerLeave={
        onPoint &&
        ((e) => {
          if (e.pointerType === 'touch') return;
          asked.current++;
          onPoint(null);
        })
      }
      onClick={
        onPick && ((e) => void find(e, (sheet) => sheet !== null && onPick(sheet)))
      }
    />
  );
}
