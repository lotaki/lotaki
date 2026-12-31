import type { Metadata } from 'next';
import Link from 'next/link';
import { Icon } from '@/components/site/icon';
import { Closing } from '@/components/site/page-parts';
import {
  AvailabilityChapter,
  CoreChapter,
  EnterpriseChapter,
  ScaleChapter,
} from '@/components/site/plan/chapters';
import { Finder } from '@/components/site/plan/finder';
import { Story } from '@/components/site/story';
import { githubUrl } from '@/lib/shared';

export const metadata: Metadata = {
  title: 'Roadmap',
  description:
    'Product roadmap for Lotaki: v1.0 core engine, v1.1 high availability, v1.2 SQL and enterprise SSO, and v2.0 multi-node clusters and WASM plugins.',
};

export default function PlanPage() {
  return (
    <>
      <div className="in">
        <Finder />
      </div>

      <div className="in">
        <Story
          label="Releases"
          items={[
            ['v10', 'v1.0 Core'],
            ['v11', 'v1.1 High Availability'],
            ['v12', 'v1.2 SQL & Enterprise'],
            ['v20', 'v2.0 Global Scale'],
          ]}
        >
          <CoreChapter />
          <AvailabilityChapter />
          <EnterpriseChapter />
          <ScaleChapter />
        </Story>
      </div>

      <Closing
        seed={38}
        title="Start on v1.0. Scale without rewrites."
        lead="Explore the architecture docs or follow upcoming releases on GitHub."
        actions={
          <>
            <Link className="btn" href="/docs/dx">
              Read the quickstart
            </Link>
            <a className="btn al" href={githubUrl}>
              <Icon name="github" />
              Follow on GitHub
            </a>
            <Link className="btn al" href="/#stack">
              Why one engine
            </Link>
          </>
        }
        points={[
          [
            'Zero-rewrite upgrade path',
            'Every release through v1.2 keeps your data files and application code intact. In v2.0, only tenants you explicitly shard rewrite files.',
          ],
          [
            'Open architecture & licence',
            <>
              Apache 2.0 for the core engine, query languages, and server library. Detailed
              contributor specs live in the <Link href="/docs/project-plan">engineering plan</Link>.
            </>,
          ],
        ]}
      />
    </>
  );
}
