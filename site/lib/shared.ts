import { createGetUrl } from 'fumadocs-core/source';

export const appName = 'Lotaki';
export const docsRoute = '/docs';
export const docsImageRoute = '/og/docs';

/** Lotaki has no public repository yet, so this is the profile it will appear on. */
export const githubUrl = 'https://github.com/xraph';

const getImageUrl = createGetUrl(docsImageRoute);

export function getPageImageUrl(page: { slugs: string[]; locale?: string }) {
  const segments = [...page.slugs, 'image.png'];

  return { segments, url: getImageUrl(segments, page.locale) };
}
