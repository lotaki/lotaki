'use client';

import { IconButton, IconGo, Sign, useAsk, useStudio } from '@lotaki/studio/ui';
import './branches.css';
import { useEnter } from './enter';
import { MAIN, nameOfScope } from './share';
import { partsOf } from './words';

/**
 * On top of every page while you're in a branch, because writing to the wrong copy is easy. On a page
 * that's the same in every branch it says so.
 */
export default function BranchBar() {
  const { branch, page, tenant } = useStudio();
  const all = useAsk('branches', (s) => s.list());
  const enter = useEnter();
  // the page of the branches says it all itself
  if (!branch || !page || page.id === 'branches' || all.state !== 'ready') return null;
  const here = all.value.branches.find((b) => b.name === branch);
  if (!here) return null;
  const about = here.gone
    ? `${here.gone.toLowerCase()}, so there's nothing in it any more.`
    : page.follows
      ? `${partsOf(here)} different from ${nameOfScope(here.parent)}${here.waits ? '. It waits for you, so you can only look' : ''}`
      : `${page.title} belong to ${tenant}, so this is the same in every branch.`;
  return (
    <div className={page.follows ? 'bbr' : 'bbr all'} role="group" aria-label="The branch you're in">
      <Sign of="branches" />
      <p>
        <b>{branch}</b> <span>{about}</span>
      </p>
      <IconGo of="compare" label="See the difference" page="branches" rest={[branch]} />
      <IconButton of="close" label={`Leave ${branch}`} tip={`Back to ${MAIN}`} onClick={() => enter('')} />
    </div>
  );
}
