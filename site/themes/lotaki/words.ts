/**
 * What a text says and another one doesn't, or nothing if it's all there. It counts letters and digits, so
 * it doesn't matter where they are now, or how the words were cut into pieces on the way.
 */
export function missing(before: string, after: string) {
  if (!more(before, after, LETTER).length) return;
  const gone = more(before, after, WORD);
  // one that's nowhere at all is easier to find than one that's there too few times
  const nowhere = gone.filter((word) => !after.includes(word));
  return [...new Set(nowhere.length ? nowhere : gone)].slice(0, 5).join(', ');
}

/** The pieces that are in the first text more often than in the second. */
function more(before: string, after: string, piece: RegExp) {
  const left = new Map<string, number>();
  for (const [p] of after.matchAll(piece)) left.set(p, (left.get(p) ?? 0) + 1);
  return [...before.matchAll(piece)].flatMap(([p]) => {
    const n = left.get(p) ?? 0;
    left.set(p, n - 1);
    return n > 0 ? [] : p;
  });
}

const LETTER = /[\p{L}\p{N}]/gu;
const WORD = /[\p{L}\p{N}\p{M}]+/gu;
