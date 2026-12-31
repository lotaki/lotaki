/*
 * The first thing you see is made while Studio is built, without a browser. So it can't know what this browser
 * keeps, and a menu you folded would start wide. This runs right after it, before anything is drawn.
 */

/** Where this browser keeps whether the menu is folded, and whether motion is paused. */
export const MENU_FOLDED = 'lotaki-studio-slim';
export const MOTION = 'lotaki-studio-motion';
/** Where an editor keeps how wide its list is and whether it's folded, and how wide it is until you choose. */
export const LIST_WIDTH = 'lotaki-studio-list-width';
export const LIST_FOLDED = 'lotaki-studio-list-folded';
export const LIST_START = 240;

/**
 * The script for the page. It does what core/opening.tsx and core/shimmer.tsx do a moment later, so nothing
 * changes when they take over. `fixed` is what the edition decides, by name.
 */
export const first = (fixed: Record<string, string>) => `try {
  const fixed = ${JSON.stringify(fixed).replaceAll('<', '\\u003c')};
  const kept = (name) => fixed[name] ?? localStorage.getItem(name);
  const shell = document.querySelector('.opn');
  if (!location.hash.includes('/')) delete shell.dataset.asks;
  const within = (width) => matchMedia('(max-width: ' + width + 'px)').matches;
  if (!within(760) && (within(980) || kept('${MENU_FOLDED}'))) shell.classList.add('slim');
  if (kept('${MOTION}') || matchMedia('(prefers-reduced-motion: reduce)').matches) shell.classList.add('still');
  const editor = shell.querySelector('.edr');
  if (kept('${LIST_WIDTH}')) editor?.style.setProperty('--list', kept('${LIST_WIDTH}') + 'px');
  if (kept('${LIST_FOLDED}') === 'yes') editor?.setAttribute('data-folded', 'true');
} catch {}`;
