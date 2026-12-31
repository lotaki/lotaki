import type { Metadata } from 'next';
import Link from 'next/link';
import { Icon } from '@/components/site/icon';
import { Closing } from '@/components/site/page-parts';
import {
  AfterChapter,
  CutChapter,
  PreviewsChapter,
  RisksChapter,
  SettledChapter,
} from '@/components/site/plan/chapters';
import { Finder } from '@/components/site/plan/finder';
import { Story } from '@/components/site/story';
import { githubUrl } from '@/lib/shared';

export const metadata: Metadata = {
  title: 'The plan',
  description:
    'What gets built in Lotaki, and in what order. Phase 0 is done and phase 1 (the storage core) is underway.',
};

export default function PlanPage() {
  return (
    <>
      <div className="in">
        <Finder />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['previews', 'Previews'],
            ['after', 'After 1.0'],
            ['cut', 'What goes first'],
            ['risks', 'What could go wrong'],
            ['settled', 'Already decided'],
          ]}
        >
          <PreviewsChapter />
          <AfterChapter />
          <CutChapter />
          <RisksChapter />
          <SettledChapter />
        </Story>
      </div>

      <Closing
        seed={38}
        title="Phase 1 is underway."
        lead="The design is open to inspect while the storage core is being built."
        actions={
          <>
            <a className="btn" href={githubUrl}>
              <Icon name="github" />
              Follow xraph on GitHub
            </a>
            <Link className="btn al" href="/#plan">
              Every phase and its test
            </Link>
          </>
        }
        points={[
          [
            "When you'll see the code",
            'Phase 1 (the storage core) is underway now. The plan is to open the public repository once live queries work, at the end of phase 4.',
          ],
          [
            'Licence',
            'Apache 2.0 for the core engine and server library.',
          ],
        ]}
      />
    </>
  );
}
