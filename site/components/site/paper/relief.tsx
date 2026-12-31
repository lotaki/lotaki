'use client';

import { useEffect, useRef, useSyncExternalStore } from 'react';
import * as stage from './stage';
import { solid, type Picture } from './types';

type Props = {
  picture: Picture;
  className?: string;
};

/**
 * A relief of cut paper. It's decoration, so the words next to it have to say the same thing.
 */
export function Relief({ picture, className }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const relief = useRef<stage.Relief | null>(null);

  useEffect(() => {
    const r = stage.add(canvas.current!);
    relief.current = r;
    return () => stage.remove(r);
  }, []);
  useEffect(() => stage.show(relief.current!, picture), [picture]);

  return (
    <canvas
      ref={canvas}
      className={className}
      data-sheets={solid(picture.sheets)}
      aria-hidden="true"
    />
  );
}

/** False while the reader has paused motion, or asked their computer for less of it. */
export const useMotion = () => useSyncExternalStore(stage.subscribe, stage.isPlaying, () => true);
