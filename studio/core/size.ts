import { useSyncExternalStore } from 'react';

const subscribe = (listener: () => void) => {
  addEventListener('resize', listener);
  return () => removeEventListener('resize', listener);
};
const within = (width: number) => matchMedia(`(max-width: ${width}px)`).matches;
const read = () => (within(760) ? 'phone' : within(980) ? 'middle' : 'wide');

/**
 * How much room there is. On a phone there's a bar under the page, in the middle the menu is only its
 * icons and opens over the page, and with more than that you choose. core/small.css and core/first.ts have the same widths.
 */
export const useSize = () => useSyncExternalStore(subscribe, read, () => 'wide');
