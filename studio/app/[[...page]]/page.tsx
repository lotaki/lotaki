import { facts } from '../facts';

type Props = { params: Promise<{ page?: string[] }> };

export const dynamicParams = false;
/** The top address, and one for each page in the edition. */
export const generateStaticParams = () => [
  { page: [] },
  ...facts.pages.map(({ id }) => ({ page: id.split('/') })),
];

export async function generateMetadata({ params }: Props) {
  const id = (await params).page?.join('/') ?? facts.home;
  return { title: facts.pages.find((p) => p.id === id)!.title };
}

/** Every address is a file, and the app in the layout draws what's in it. */
export default function Page() {
  return null;
}
