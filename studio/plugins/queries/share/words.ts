function distance(a: string, b: string) {
  let line = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++)
      next[j] = Math.min(line[j] + 1, next[j - 1] + 1, line[j - 1] + Number(a[i - 1] !== b[j - 1]));
    line = next;
  }
  return line[b.length];
}
/** The name you probably meant, when no more than `most` letters are different. */
export function didYouMean(word: string, from: Iterable<string>, most: number) {
  const near = [...from]
    .map((name) => ({ name, far: distance(word.toLowerCase(), name.toLowerCase()) }))
    .toSorted((a, b) => a.far - b.far)[0];
  // with nothing to choose from there's nothing you could have meant
  return near && near.far <= most ? `Did you mean "${near.name}"?` : undefined;
}
