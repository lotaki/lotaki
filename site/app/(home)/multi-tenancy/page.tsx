import type { Metadata } from 'next';
import Link from 'next/link';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';
import {
  FitChapter,
  HowItWorksChapter,
  ScaleChapter,
  UseCasesChapter,
} from '@/components/site/tenancy/chapters';
import { TenancyHero } from '@/components/site/tenancy/hero';

export const metadata: Metadata = {
  title: 'Multi-Tenancy',
  description:
    'Native multi-tenancy inside one Rust database: key-prefixed isolation, independent write lanes, fair scheduling, per-tenant keys, and live tenant moves.',
};

export default function MultiTenancyPage() {
  return (
    <>
      <div className="in">
        <TenancyHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['fit', 'How it fits'],
            ['mechanics', 'Under the hood'],
            ['use-cases', 'Use cases today'],
            ['scale', 'Scale path'],
          ]}
        >
          <FitChapter />
          <HowItWorksChapter />
          <UseCasesChapter />
          <ScaleChapter />
        </Story>
      </div>

      <Closing
        seed={126}
        title="Isolate every customer. Keep one engine to run."
        lead="Combine native tenant boundaries with built-in permissions, auth, and cryptographic erasure."
        actions={
          <>
            <Link className="btn" href="/permissions">
              Explore permissions
            </Link>
            <Link className="btn al" href="/security">
              Security &amp; erasure
            </Link>
            <Link className="btn al" href="/docs/scale">
              Read scale spec
            </Link>
          </>
        }
        points={[
          [
            'No tenant_id roulette',
            'Every storage key, index, unique rule, and log entry starts with an immutable 8-byte tenant ID checked at the API boundary.',
          ],
          [
            'Grow without rewrites',
            'Move a hot enterprise tenant to a dedicated lane or host with one atomic home flip while branches, history, and live tokens stay valid.',
          ],
        ]}
      />
    </>
  );
}
