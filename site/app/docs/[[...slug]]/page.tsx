import { isValidElement, type ComponentProps, type ReactNode } from 'react';
import type { Metadata } from 'next';
import { notFound } from 'next/navigation';
import Link from 'fumadocs-core/link';
import { DocsPage } from 'fumadocs-ui/layouts/docs/page';
import defaultComponents from 'fumadocs-ui/mdx';
import { getPageImageUrl } from '@/lib/shared';
import {
  follow,
  getAround,
  getShelves,
  getSource,
  leftOut,
  pictureIn,
  type Around,
  type Page,
} from '@/lib/source';
import { LotakiFront } from '@/themes/lotaki/front';
import { headings } from '@/themes/lotaki/heading';
import { show } from '@/themes/lotaki/markdown';
import { LotakiPage } from '@/themes/lotaki/page';

type Props = PageProps<'/docs/[[...slug]]'>;

const FRONT = 'Lotaki Documentation';
const ABOUT =
  'Developer guides, architecture references, query languages, AI agent design, and the engineering roadmap for Lotaki.';
const FIRST = ['dx', 'design', 'project-plan'];

export default async function DocsRoute({ params }: Props) {
  const { slug } = await params;
  if (!slug) return <Front />;
  const page = (await getSource()).getPage(slug);
  if (!page) notFound();

  const { body, toc } = await layOut(page);
  return (
    <LotakiPage
      title={page.data.title}
      about={page.data.description}
      group={(await getShelves()).find((s) => s.pages.includes(page))}
      toc={toc}
      markdownUrl={`${page.url}.md`}
    >
      {body}
    </LotakiPage>
  );
}

/** The document as a page. One that can't be is there as it's written, and the build tells you why. */
async function layOut(page: Page) {
  const { text, problem } = page.data;
  try {
    if (problem) throw new Error(problem);
    const around = await getAround();
    const components = {
      ...defaultComponents,
      ...headings,
      a: linkFrom(around, page),
      img: pictureFrom(around, page),
    };
    const { lost, ...shown } = await show(text, components);
    if (lost) console.warn(`${page.path} says more than its page. Look for: ${lost}`);
    return shown;
  } catch (error) {
    console.warn(`${page.path} is shown as it's written: ${(error as Error).message}`);
    return { body: <pre data-as-written="">{text}</pre>, toc: [] };
  }
}

/**
 * The documents link to each other by file name. You get the page, and its title to click on. A file that
 * isn't a document has no page, so that's only its name.
 */
function linkFrom(around: Around, page: Page) {
  return function DocsLink({ href = '', children, ...props }: ComponentProps<'a'>) {
    if (/^(#|\/\/|[a-z][a-z\d+.-]*:)/i.test(href)) {
      return (
        <Link {...props} href={href}>
          {children}
        </Link>
      );
    }
    const found = follow(around, page, href);
    if (!found) {
      if (/\.(md|mdx|markdown)([?#]|$)/i.test(href))
        console.warn(`${page.path} links to ${href}, which has no page.`);
      return children;
    }
    const named = /^[^\s#]+\.(md|mdx|markdown)(#\S*)?$/i.test(wordsIn(children));
    return (
      <Link {...props} href={found.url}>
        {named ? found.page.data.title : children}
      </Link>
    );
  };
}

/** A picture that isn't there leaves its description behind. */
function pictureFrom(around: Around, page: Page) {
  return async function DocsPicture({ src, alt, ...props }: ComponentProps<'img'>) {
    const from = String(src);
    const there = await pictureIn(around, page, from);
    if (there) return <img {...props} src={there} alt={alt} loading="lazy" />;
    console.warn(
      `${page.path} can't show ${from}. It takes a PNG, JPEG, GIF, WebP, AVIF or SVG in docs, or in the public folder if it starts with a /, and capitals count.`,
    );
    return alt || from;
  };
}

function wordsIn(node: ReactNode): string {
  if (Array.isArray(node)) return node.map(wordsIn).join('');
  return isValidElement<{ children?: ReactNode }>(node)
    ? wordsIn(node.props.children)
    : String(node);
}

async function Front() {
  for (const file of await leftOut())
    console.warn(`docs/${file} can't be opened, so it isn't on the site.`);
  const source = await getSource();
  const first = FIRST.flatMap((slug) => source.getPage([slug]) ?? []);
  return (
    <DocsPage
      full
      tabIndex={-1}
      data-front=""
      breadcrumb={{ enabled: false }}
      footer={{ enabled: false }}
    >
      <LotakiFront
        title="Lotaki documentation,"
        lead="architecture, query languages, and engine specs."
        shelves={(await getShelves()).map((shelf) => ({
          ...shelf,
          pages: shelf.pages.map(({ url, data }) => ({
            url,
            title: data.title,
            about: data.description,
            draft: data.draft,
          })),
        }))}
      >
        <section data-first-read="" hidden={!first.length}>
          <h2>
            That&apos;s a lot of reading. <span>Start here.</span>
          </h2>
          <ul>
            {first.map((page) => (
              <li key={page.url}>
                <Link href={page.url}>
                  <b>{page.data.title}</b>
                  <span>{page.data.description}</span>
                </Link>
              </li>
            ))}
          </ul>
        </section>
      </LotakiFront>
    </DocsPage>
  );
}

export async function generateStaticParams() {
  return [{ slug: [] }, ...(await getSource()).generateParams()];
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { slug } = await params;
  if (!slug) return { title: FRONT, description: ABOUT };
  const page = (await getSource()).getPage(slug);
  if (!page) notFound();

  return {
    title: page.data.title,
    description: page.data.description,
    openGraph: { images: getPageImageUrl(page).url },
  };
}
