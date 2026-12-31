import type { Metadata } from 'next';
import Link from 'next/link';
import {
  CatalogChapter,
  RuntimeChapter,
  SpotlightChapter,
  SurfaceChapter,
} from '@/components/site/extensions/chapters';
import { ExtensionsHero } from '@/components/site/extensions/hero';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Extensions',
  description:
    'Built-in, optional, and planned Lotaki extensions: full-text search, vectors, graph, auth, anomaly watch, knowledge graphs, SQL, and WebAssembly plugins.',
};

export default function ExtensionsPage() {
  return (
    <>
      <div className="in">
        <ExtensionsHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['catalog', 'Extension catalog'],
            ['surface', 'Plugin API'],
            ['spotlight', 'Auth & Watch'],
            ['runtime', 'Native & WASM'],
          ]}
        >
          <CatalogChapter />
          <SurfaceChapter />
          <SpotlightChapter />
          <RuntimeChapter />
        </Story>
      </div>

      <Closing
        seed={76}
        title="Build on the same API the core uses."
        lead="Read the full plugin contract or explore how Lotaki isolates every tenant and workload."
        actions={
          <>
            <Link className="btn" href="/docs/plugins">
              Read plugin docs
            </Link>
            <Link className="btn al" href="/how-it-works">
              Explore the engine
            </Link>
            <Link className="btn al" href="/plan">
              Roadmap
            </Link>
          </>
        }
        points={[
          [
            'Plugin test kit included',
            'Verify custom indexes against full rebuilds, hooks under transaction retries, and workers under mid-step process kills.',
          ],
          [
            'Optional Studio UI',
            'Bundle custom Studio screens right into the single server binary with per-page CSP hashes and no Node runtime in production.',
          ],
        ]}
      />
    </>
  );
}
