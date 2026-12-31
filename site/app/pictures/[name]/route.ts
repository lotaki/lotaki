import { notFound } from 'next/navigation';
import { getPictures } from '@/lib/source';

export const revalidate = false;

export async function GET(_req: Request, { params }: RouteContext<'/pictures/[name]'>) {
  const picture = (await getPictures()).get((await params).name);
  if (!picture) notFound();

  return new Response(picture.bytes, { headers: { 'Content-Type': picture.type } });
}

export async function generateStaticParams() {
  return [...(await getPictures()).keys()].map((name) => ({ name }));
}
