import type { Metadata } from 'next';
import Link from 'next/link';
import { ConnectChapter, OrdersChapter, RunningChapter } from '@/components/site/agents/control';
import { AgentsHero } from '@/components/site/agents/hero';
import { MemoryChapter, ProposeChapter, SawChapter } from '@/components/site/agents/history';
import { StudioPicture } from '@/components/site/agents/studio-picture';
import { Closing, Simulation } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Agents',
  description:
    'Lotaki treats an AI agent as a user, so you can see what it read, what it believed and what it changed. It is in active development.',
};

export default function AgentsPage() {
  return (
    <>
      <div className="in">
        <AgentsHero />
        <Simulation />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['saw', 'What it saw'],
            ['memory', 'What it remembers'],
            ['propose', 'Asking first'],
            ['orders', 'Being told what to do'],
            ['connect', 'Its tools'],
            ['running', 'Running inside'],
          ]}
        >
          <SawChapter />
          <MemoryChapter />
          <ProposeChapter />
          <OrdersChapter />
          <ConnectChapter />
          <RunningChapter />
        </Story>
      </div>

      <div className="band">
        <div className="in">
          <h2 className="say">
            <span>Give it a brain, a memory and some limits.</span> Studio shows you what
            you&apos;ve made.
          </h2>
          <StudioPicture />
        </div>
      </div>

      <Closing
        seed={36}
        title="You can connect one in preview 0.3."
        lead="Lotaki runs them itself from 0.4, and phase 1 (the storage core) is underway now."
        actions={
          <>
            <Link className="btn" href="/plan">
              See the plan
            </Link>
            <Link className="btn al" href="/#undo">
              Undo a run
            </Link>
          </>
        }
        points={[
          [
            "How it'll be tested",
            'Agents get ten everyday tasks with only the docs and the tools. We count how many first attempts work, how many tries it takes and how many tokens they use.',
          ],
          [
            'A bad one, on purpose',
            "A badly behaved agent tries to delete data, read another customer and run forever. The phase isn't finished until it can't.",
          ],
        ]}
      />
    </>
  );
}
