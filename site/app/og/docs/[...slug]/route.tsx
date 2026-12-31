import { getSource } from '@/lib/source';
import { readFile } from 'node:fs/promises';
import { notFound } from 'next/navigation';
import { generateOGImage } from 'fumadocs-ui/og';
import { appName, getPageImageUrl } from '@/lib/shared';

export const revalidate = false;

const logo = readFile(`${process.env.SITE_FOLDER}/app/icon.svg`, 'base64');

export async function GET(_req: Request, { params }: RouteContext<'/og/docs/[...slug]'>) {
  const { slug } = await params;
  const page = (await getSource()).getPage(slug.slice(0, -1));
  if (!page) notFound();

  try {
    return await draw(page.data);
  } catch (error) {
    // some letters are too much for what draws it
    console.warn(
      `${page.path} has a picture to share without its title: ${(error as Error).message}`,
    );
    return draw({ title: 'A Lotaki document' });
  }
}

async function draw({ title, description }: { title: string; description?: string }) {
  const picture = generateOGImage({
    // there's room for about this much, and drawing more takes for ever
    title: title.slice(0, 200),
    description: description?.slice(0, 400),
    site: appName,
    icon: <img src={`data:image/svg+xml;base64,${await logo}`} width={64} height={64} alt="" />,
    primaryColor: 'rgba(43, 138, 152, 0.45)',
    primaryTextColor: '#86d3c6',
  });
  // it's only drawn when somebody reads it
  return new Response(await picture.arrayBuffer(), picture);
}

export async function generateStaticParams() {
  return (await getSource()).getPages().map((page) => ({
    lang: page.locale,
    slug: getPageImageUrl(page).segments,
  }));
}
