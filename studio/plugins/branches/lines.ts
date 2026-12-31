export type Line = { is: 'same' | 'in' | 'out'; text: string };

/** Two texts line by line: what stayed, what came and what went. The fewest changes there can be. */
export function linesOf(before = '', after = ''): Line[] {
  const [old, now] = [before, after].map((t) => (t ? t.split('\n') : []));
  /** How many lines the rest of both have in common, from here on. */
  const common = Array.from({ length: old.length + 1 }, () => new Array<number>(now.length + 1).fill(0));
  for (let i = old.length - 1; i >= 0; i--)
    for (let j = now.length - 1; j >= 0; j--)
      common[i][j] = old[i] === now[j] ? common[i + 1][j + 1] + 1 : Math.max(common[i + 1][j], common[i][j + 1]);
  const lines: Line[] = [];
  let [i, j] = [0, 0];
  while (i < old.length || j < now.length) {
    if (i < old.length && j < now.length && old[i] === now[j]) {
      lines.push({ is: 'same', text: old[i++] });
      j++;
    } else if (i < old.length && (j === now.length || common[i + 1][j] >= common[i][j + 1])) lines.push({ is: 'out', text: old[i++] });
    else lines.push({ is: 'in', text: now[j++] });
  }
  return lines;
}
