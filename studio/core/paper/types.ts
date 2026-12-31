/** One sheet of cut paper. */
export type Sheet = {
  /** Sheets that keep their id glide to their new place, and new ones drop in. */
  id: string | number;
  /** How far up the hill it is cut, 0 to 1. Above 1 it isn't there. */
  t: number;
  /** Colour, as #rrggbb. */
  c: string;
  /** Only its cut line, no paper. */
  outline?: boolean;
  /** How far it has slid, in parts of the hill. */
  x?: number;
  y?: number;
  /** How far it is lifted off the pile. */
  lift?: number;
  hidden?: boolean;
};

/** Where the hill sits in its canvas, in parts of the canvas, and which hill it is. */
export type View = {
  x?: number;
  y?: number;
  rx?: number;
  ry?: number;
  /** Size of the shapes. */
  scale?: number;
  seed?: number;
};

export type Picture = {
  sheets: Sheet[];
  view?: View | ((width: number) => View);
  caption?: string;
};

/** What the renderer is handed for one sheet. Every value may be halfway to where it's going. */
export type Drawn = {
  t: number;
  c: number[];
  outline: number;
  x: number;
  y: number;
  lift: number;
  visible: number;
};

/** A view in pixels. `density` is pixels per CSS pixel and `time` makes the hill drift. */
export type PixelView = {
  x: number;
  y: number;
  rx: number;
  ry: number;
  unit: number;
  seed: number;
  density: number;
  time: number;
  /** How dark the shadow on the bare page is, from 0 to 1. */
  ground: number;
};

/** `n` sheets, evenly spaced up the hill. */
export function pile(
  n: number,
  look: (i: number) => Omit<Sheet, 'id' | 't'> & Partial<Pick<Sheet, 'id' | 't'>>,
  top = 0.8,
  firstId = 0,
): Sheet[] {
  return Array.from({ length: n }, (_, i) => ({
    id: firstId + i,
    t: 0.05 + ((top - 0.05) * i) / Math.max(1, n - 1),
    ...look(i),
  }));
}

/** Sheets that are really there, not outlines. */
export const solid = (sheets: Sheet[]) => sheets.filter((s) => !s.outline && s.t < 1).length;
