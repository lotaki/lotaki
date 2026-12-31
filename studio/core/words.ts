/* Small helpers with words and lists. Plain Node runs this file as well, so there's nothing of React in it. */

export const num = (n: number) => n.toLocaleString('en-US');
export const plural = (n: number, word: string) => `${num(n)} ${word}${n === 1 ? '' : 's'}`;
/** `list` with `item` taken out if it was in, and added at the end if it wasn't. */
export const flip = <T>(list: T[], item: T) =>
  list.includes(item) ? list.filter((x) => x !== item) : [...list, item];

/** Class names in one line, without the ones that are missing. With none left there's no class at all. */
export const names = (...all: (string | false | undefined)[]) =>
  all.filter(Boolean).join(' ') || undefined;

/**
 * What you type as the name of something, the way code writes it: lower case and digits, with `gap` for
 * everything else. With a dash it can start with a digit. One at the end stays, because you may still be typing.
 */
export const cleaned = (typed: string, most: number, gap: '_' | '-' = '_') =>
  typed
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, gap)
    .replace(gap === '-' ? /^-/ : /^[_0-9]+/, '')
    .slice(0, most);
