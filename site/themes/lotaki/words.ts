/**
 * What a text says and another one doesn't, or nothing if it's all there. It counts letters and digits, so
 * it doesn't matter where they are now, or how the words were cut into pieces on the way.
 */
export function missing(before: string, after: string) {
  const left = new Map<string, number>();
  for (const [c] of after.matchAll(LETTER)) left.set(c, (left.get(c) ?? 0) + 1);
  let gone = '';
  for (const [c] of before.matchAll(LETTER)) {
    const n = left.get(c) ?? 0;
    if (n) left.set(c, n - 1);
    else gone += c;
  }
  if (!gone) return;
  const words = before.match(WORD)!.filter((word) => !after.includes(word));
  return [...new Set(words)].slice(0, 5).join(', ') || gone.slice(0, 40);
}

const LETTER = /[\p{L}\p{N}]/gu;
const WORD = /[\p{L}\p{N}\p{M}]+/gu;
