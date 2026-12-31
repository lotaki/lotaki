import type { Metadata } from 'next';
import Link from 'next/link';
import { Closing } from '@/components/site/page-parts';
import { Builder } from '@/components/site/queries/builder';
import {
  ChangeChapter,
  FunctionsChapter,
  LiveChapter,
  PipelinesChapter,
  WaysChapter,
  WrongChapter,
} from '@/components/site/queries/chapters';
import { Story } from '@/components/site/story';
import { Code } from '@/components/site/ui';

export const metadata: Metadata = {
  title: 'Pipelines & Functions',
  description:
    'Query Lotaki with typed Rust, TypeScript, Python, and Go SDKs, 40+ step DQL pipelines, SQL, and transactional server actions and procedures.',
};

export default function QueriesPage() {
  return (
    <>
      <div className="in">
        <Builder />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['ways', 'Four interfaces'],
            ['pipelines', 'DQL pipelines'],
            ['functions', 'Server functions'],
            ['change', 'Safe writes'],
            ['wrong', 'Self-healing errors'],
            ['live', 'Live queries'],
          ]}
        >
          <WaysChapter />
          <PipelinesChapter />
          <FunctionsChapter />
          <ChangeChapter />
          <WrongChapter />
          <LiveChapter />
        </Story>
      </div>

      <Closing
        seed={33}
        title="Now put AI agents on the same engine."
        lead="Agents call the exact same queries, pipelines, and server functions under database-enforced limits."
        actions={
          <>
            <Link className="btn" href="/agents">
              Explore agents
            </Link>
            <Link className="btn al" href="/docs/dx">
              SDK &amp; function docs
            </Link>
            <Link className="btn al" href="/how-it-works">
              How it works
            </Link>
          </>
        }
        points={[
          [
            'Zero-Rust quickstart',
            <>
              <Code
                label="Install Lotaki for TypeScript or Python"
                lang="toml"
                text={'npx lotaki dev\npip install lotaki && lotaki dev'}
              />
              <p>
                Ships the prebuilt engine binary for macOS and Linux. No Rust toolchain and no
                Docker required.
              </p>
            </>,
          ],
          [
            'Instant in-memory tests',
            <>
              <Code
                label="A test database in Rust"
                lang="rust"
                text="let db = lotaki::test().await;"
              />
              <p>
                One isolated database per test, in memory, with a controllable clock and zero
                containers to clean up.
              </p>
            </>,
          ],
          [
            'SQL and Postgres wire in v1.2',
            'Connect Metabase, Grafana, Tableau, and existing SQL tools straight into the same engine and permission rules.',
          ],
        ]}
      />
    </>
  );
}
