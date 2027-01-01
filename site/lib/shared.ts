import { createGetUrl } from 'fumadocs-core/source';

export const appName = 'Lotaki';
export const docsRoute = '/docs';
export const docsImageRoute = '/og/docs';

/** Public Lotaki repository on GitHub. */
export const githubUrl = 'https://github.com/lotaki/lotaki';

const getImageUrl = createGetUrl(docsImageRoute);

export function getPageImageUrl(page: { slugs: string[]; locale?: string }) {
  const segments = [...page.slugs, 'image.png'];

  return { segments, url: getImageUrl(segments, page.locale) };
}
