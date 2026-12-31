import type { Metadata } from 'next';
import Link from 'next/link';
import { ConnectChapter, OrdersChapter, RunningChapter } from '@/components/site/agents/control';
import { AgentsHero } from '@/components/site/agents/hero';
import { MemoryChapter, ProposeChapter, SawChapter } from '@/components/site/agents/history';
import { StudioPicture } from '@/components/site/agents/studio-picture';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Agents',
  description:
    'Database-native AI agents with per-run audit logs, schema-enforced permissions, private branches for approvals, crash-safe execution, and one-click rollback.',
};

export default function AgentsPage() {
  return (
    <>
      <div className="in">
        <AgentsHero />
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
            <span>Models, memory, and guardrails in one place.</span> Inspect every run in Lotaki
            Studio.
          </h2>
          <StudioPicture />
        </div>
      </div>

      <Closing
        seed={36}
        title="Ship autonomous agents without risking production data."
        lead="Connect external agents over MCP, or run crash-safe durable agents right next to your tables."
        actions={
          <>
            <Link className="btn" href="/docs/ai">
              Read the agent docs
            </Link>
            <Link className="btn al" href="/security">
              Security &amp; guardrails
            </Link>
            <Link className="btn al" href="/#undo">
              Undo a run
            </Link>
          </>
        }
        points={[
          [
            'Commit-path enforcement',
            'Prompt injection cannot bypass database permissions. Row caps, read scopes, and human approval gates execute inside the transaction commit path.',
          ],
          [
            'Complete run observability',
            'Every run logs the exact rows it read, the facts it stored, and the writes it committed, so auditing and rollback take seconds.',
          ],
        ]}
      />
    </>
  );
}
