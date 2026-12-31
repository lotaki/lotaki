import type { Metadata } from 'next';
import Link from 'next/link';
import { Closing } from '@/components/site/page-parts';
import { Builder } from '@/components/site/queries/builder';
import {
  ChangeChapter,
  LiveChapter,
  WaysChapter,
  WrongChapter,
} from '@/components/site/queries/chapters';
import { Story } from '@/components/site/story';
import { Code } from '@/components/site/ui';

export const metadata: Metadata = {
  title: 'Queries',
  description:
    'Build a question one step at a time, and read it in Rust, TypeScript or DQL. Lotaki is in active development.',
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
            ['ways', 'Four ways to ask'],
            ['change', 'Changing rows'],
            ['wrong', 'Getting it wrong'],
            ['live', 'Staying live'],
          ]}
        >
          <WaysChapter />
          <ChangeChapter />
          <WrongChapter />
          <LiveChapter />
        </Story>
      </div>

      <Closing
        seed={33}
        title="Now let something else do the asking."
        lead="Agents use the same queries, with tighter limits."
        actions={
          <>
            <Link className="btn" href="/agents">
              Agents
            </Link>
            <Link className="btn al" href="/how-it-works">
              How it works
            </Link>
          </>
        }
        points={[
          [
            'Testing',
            <>
              <Code label="A test database in Rust" text="let db = lotaki::test().await;" />
              <p>
                One database per test, in memory, with nothing to start and nothing to clean up.
              </p>
            </>,
          ],
          [
            'SQL',
            "It comes after 1.0, for reporting tools and people who already know it. If one of the four ways has to wait longer, it's this one.",
          ],
        ]}
      />
    </>
  );
}
