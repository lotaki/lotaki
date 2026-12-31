import type { Metadata } from 'next';
import Link from 'next/link';
import { Growing, Profiles } from '@/components/site/how/growing';
import { HowHero } from '@/components/site/how/hero';
import { LogChapter, PastChapter, SearchChapter } from '@/components/site/how/log';
import { ArchitectureChapter, CompareChapter } from '@/components/site/how/structure';
import { ClashChapter, SafetyChapter } from '@/components/site/how/writes';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'How it works',
  description:
    'Inside Lotaki’s five-layer Rust architecture, how it compares to multi-database stacks and managed alternatives, and how one WAL keeps writes, search, and backups in sync.',
};

export default function HowPage() {
  return (
    <>
      <div className="in">
        <HowHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['architecture', 'Engine layers'],
            ['compare', 'Vs. alternatives'],
            ['clash', 'Two people, one row'],
            ['safe', 'Durability'],
            ['log', 'One record'],
            ['search', 'Zero-lag search'],
            ['past', 'Time travel'],
          ]}
        >
          <ArchitectureChapter />
          <CompareChapter />
          <ClashChapter />
          <SafetyChapter />
          <LogChapter />
          <SearchChapter />
          <PastChapter />
        </Story>
      </div>

      <div className="band">
        <div className="in">
          <h2 className="say">
            <span>Start in one folder.</span> Scale to a cluster without rewriting code.
          </h2>
          <Growing />
          <div className="half">
            <div className="dot">
              <div>
                <Profiles />
              </div>
              <div className="tx">
                <h3>Two lines of settings</h3>
                <p className="mu">
                  You say what the machine is for and how much memory it can have, and Lotaki shares
                  that out. When you want to see what it chose, <code>lotaki config explain</code>{' '}
                  prints every value and where it came from.
                </p>
              </div>
            </div>
            <div className="dot">
              <div>
                <div className="win">
                  <div className="v0">
                    <div className="kv">
                      <span>Whole database, to 14:05 today</span>
                      <span className="k">Ready</span>
                    </div>
                    <div className="kv">
                      <span>Only Northwind, to 09:00 on Monday</span>
                      <span className="k">Ready</span>
                    </div>
                    <div className="kv">
                      <span>Stored files</span>
                      <span className="mu">Backed up once each</span>
                    </div>
                    <div className="kv">
                      <span>Object storage unreachable for 2 days</span>
                      <span className="r">Gap recorded</span>
                    </div>
                  </div>
                </div>
              </div>
              <div className="tx">
                <h3>Backups that never stop</h3>
                <p className="mu">
                  <code>lotaki backup</code> streams the log to object storage all the time, so you
                  can restore the whole database or a single customer to a moment you choose. If
                  there&apos;s a gap, it tells you.
                </p>
              </div>
            </div>
          </div>
        </div>
      </div>

      <Closing
        seed={31}
        title="Built for durability from byte one."
        lead="Next, see how one query pipeline handles filters, search, joins, and live streams."
        actions={
          <>
            <Link className="btn" href="/queries">
              Explore queries
            </Link>
            <Link className="btn al" href="/security">
              Security &amp; isolation
            </Link>
            <Link className="btn al" href="/plan">
              Roadmap
            </Link>
          </>
        }
        points={[
          [
            'Consistent by construction',
            'Full-text, vector, and columnar indexes merge recent uncommitted log entries at read time, so queries always reflect your latest write.',
          ],
          [
            'Scale without rewrites',
            'Start embedded in one folder, scale across multi-tenant lanes on a single server, and expand to replicas and clusters in v1.1 and v2.0 with the same application code.',
          ],
        ]}
      />
    </>
  );
}
