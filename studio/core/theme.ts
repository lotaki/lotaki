import { useSyncExternalStore } from 'react';
import { isFixed, kept } from './kept';

/*
 * Light or dark. It's what your computer asks for until you choose the other one, and choosing back what
 * your computer has lets it follow along again. app/layout.tsx reads the same name before anything is drawn.
 * An edition can decide it for everybody.
 */
const NAME = 'lotaki-studio-theme';
const chosen = kept(NAME);
const query = () => matchMedia('(prefers-color-scheme: light)');
const asked = () => (query().matches ? 'light' : 'dark');
// the first to hear of it, whoever changed it, so everything that's drawn after it has the new colours
chosen.subscribe(() => {
  document.documentElement.dataset.theme = chosen.read();
});

/** The theme you see. */
export function theme() {
  const yours = chosen.read();
  return yours === 'light' || yours === 'dark' ? yours : asked();
}
/** Runs when the theme changes. Returns a function that stops it. */
export function subscribeTheme(run: () => void) {
  const computer = query();
  const stop = chosen.subscribe(run);
  computer.addEventListener('change', run);
  return () => {
    stop();
    computer.removeEventListener('change', run);
  };
}
export const useTheme = () => useSyncExternalStore(subscribeTheme, theme);

/** Whether there's anything to choose. */
export const isThemeFixed = () => isFixed(NAME);
/** Goes to the other theme. */
export function flipTheme() {
  const other = theme() === 'light' ? 'dark' : 'light';
  chosen.write(other === asked() ? '' : other);
}
