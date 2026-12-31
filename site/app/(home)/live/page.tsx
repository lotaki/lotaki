import type { Metadata } from 'next';
import Link from 'next/link';
import { ClientsChapter, StrategiesChapter, StreamChapter } from '@/components/site/live/chapters';
import { LiveHero } from '@/components/site/live/hero';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Live Queries',
  description:
    'Append .live() to any Lotaki query for incremental realtime diffs, React useLive hooks, sealed reconnect tokens, and instant permission enforcement.',
};

export default function LivePage() {
  return (
    <>
      <div className="in">
        <LiveHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['stream', 'Diff stream'],
            ['strategies', 'Scaling live'],
            ['clients', 'SDKs & React'],
          ]}
        >
          <StreamChapter />
          <StrategiesChapter />
          <ClientsChapter />
        </Story>
      </div>

      <Closing
        seed={96}
        title="Realtime apps without a pub/sub broker."
        lead="Combine .live() subscriptions with CRDT merging tables for instant multiplayer workspaces."
        actions={
          <>
            <Link className="btn" href="/crdt">
              Explore CRDTs
            </Link>
            <Link className="btn al" href="/queries">
              Pipelines &amp; SDKs
            </Link>
            <Link className="btn al" href="/docs/dx">
              Read live query docs
            </Link>
          </>
        }
        points={[
          [
            'Survives dropped connections',
            'Clients resume cleanly from a sealed log position without duplicating rows or leaking newly hidden records.',
          ],
          [
            'Scales across replicas in v1.1',
            'Live query fan-out distributes across streaming read replicas automatically with zero changes to your frontend code.',
          ],
        ]}
      />
    </>
  );
}
