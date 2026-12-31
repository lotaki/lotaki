import { frontmatter } from 'fumadocs-core/content/md/frontmatter';
import { missing } from './words';

/** What a document may say about itself between two lines of `---`, before it starts. */
export type Settings = { title?: string; description?: string; draft?: string };
const KNOWN = ['title', 'description', 'draft'];
const VALUES = ['string', 'number'];

/**
 * Takes the settings off the top of a document. A line of `---` can also be just a line, with words after
 * it that nobody meant for a program, and some of those are YAML by accident. So it's only settings when
 * every bit of it means something here. Anything else is text, and you see it on the page.
 */
export function settingsOf(source: string): { settings: Settings; text: string } {
  const asWritten = { settings: {}, text: source };
  try {
    const { data, matter, content } = frontmatter(source);
    const entries = Object.entries(data as object).map(([key, value]) => [
      key,
      // version 1.10 isn't 1.1
      typeof value === 'number'
        ? (new RegExp(`^${key}: *(\\S+) *$`, 'm').exec(matter)?.[1] ?? value)
        : (value ?? ''),
    ]);
    if (entries.some(([key, value]) => !KNOWN.includes(key) || !VALUES.includes(typeof value)))
      return asWritten;
    // a comment is words too
    if (missing(matter, entries.flat().join(' '))) return asWritten;
    const said = entries.map(([key, value]) => [key, String(value).trim()]);
    return { settings: Object.fromEntries(said.filter(([, value]) => value)), text: content };
  } catch {
    return asWritten;
  }
}
