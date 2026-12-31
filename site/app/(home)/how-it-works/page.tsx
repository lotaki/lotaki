import type { Metadata } from 'next';
import Link from 'next/link';
import { Growing, Profiles } from '@/components/site/how/growing';
import { HowHero } from '@/components/site/how/hero';
import { LogChapter, PastChapter, SearchChapter } from '@/components/site/how/log';
import { ClashChapter, SafetyChapter } from '@/components/site/how/writes';
import { Closing, Simulation } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'How it works',
  description:
    'Follow a write from your code to the disk, then see what search, live screens, undo and backups do with it. Lotaki is in active development.',
};

export default function HowPage() {
  return (
    <>
      <div className="in">
        <HowHero />
        <Simulation />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['clash', 'Two people, one row'],
            ['safe', 'How safe a write is'],
            ['log', 'One record'],
            ['search', 'Search'],
            ['past', 'The past'],
          ]}
        >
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
            <span>Start in one folder.</span> Your code stays the same as it grows.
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
        title="That's the engine."
        lead="Asking it questions is the next page."
        actions={
          <>
            <Link className="btn" href="/queries">
              Queries
            </Link>
            <Link className="btn al" href="/plan">
              See the plan
            </Link>
          </>
        }
        points={[
          [
            'What still has to prove itself',
            "Search that always has the latest write gets a throwaway prototype before anything is built on it. If it's too slow, there's a simpler design to fall back on.",
          ],
          [
            "What it won't do in 1.0",
            'One customer is limited to what one commit thread can write. Splitting a huge one over several machines waits for 2.0.',
          ],
        ]}
      />
    </>
  );
}
