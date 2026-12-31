import type { Metadata } from 'next';
import Link from 'next/link';
import {
  AgentMergeChapter,
  MergeTypesChapter,
  MixChapter,
  OfflineChapter,
} from '@/components/site/crdt/chapters';
import { CrdtHero } from '@/components/site/crdt/hero';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'CRDT & Merging',
  description:
    'Conflict-free CRDT columns, collaborative RichText documents, and offline sync built directly into Lotaki tables alongside strict ACID columns.',
};

export default function CrdtPage() {
  return (
    <>
      <div className="in">
        <CrdtHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['types', 'Six merge types'],
            ['mix', 'Mixed rows'],
            ['offline', 'Offline safety'],
            ['agents', 'Agents & undo'],
          ]}
        >
          <MergeTypesChapter />
          <MixChapter />
          <OfflineChapter />
          <AgentMergeChapter />
        </Story>
      </div>

      <Closing
        seed={86}
        title="Collaborative apps without a second sync engine."
        lead="Pair CRDT tables with .live() queries to push every merged edit straight to connected screens."
        actions={
          <>
            <Link className="btn" href="/live">
              Explore live queries
            </Link>
            <Link className="btn al" href="/docs/merging">
              Read CRDT spec
            </Link>
            <Link className="btn al" href="/extensions">
              Extensions
            </Link>
          </>
        }
        points={[
          [
            'Zero overhead when off',
            'Tables without #[merge] columns pay zero extra storage or CPU cost. Turn merging on per column whenever a feature needs it.',
          ],
          [
            'Privacy & erasure intact',
            'Personal merging columns seal edits under the person’s key, and erased devices resync cleanly while unlinking author IDs.',
          ],
        ]}
      />
    </>
  );
}
