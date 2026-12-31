import type { Brand } from '../core';

/** What next.config.mjs read from the edition. The plugins themselves only load in the browser. */
export const facts: {
  brand: Brand;
  home: string;
  pages: { id: string; title: string }[];
  /** What the edition decides for everybody, by name. */
  fixed: Record<string, string>;
} = JSON.parse(process.env.STUDIO_FACTS!);
