'use client';

import type { ScopeProps } from '@lotaki/studio';
import { Go, plural, Scroll, Sign, useAsk, useStudio } from '@lotaki/studio/ui';
import type { CSSProperties } from 'react';
import './branches.css';
import { useEnter } from './enter';
import { MAIN, nameOfScope } from './share';
import { endsIn, lanesOf, paperOf } from './words';

/** The branch you're in, under the name of the tenant, and the list to go to another one. */
export default function BranchScope(props: ScopeProps) {
  const { branch } = useStudio();
  if (props.part === 'list') return <List close={props.close} />;
  return (
    <>
      <Sign of="branches" />
      <span className="sr">Branch </span>
      {nameOfScope(branch)}
    </>
  );
}

function List({ close }: { close: () => void }) {
  const { tenant, branch } = useStudio();
  const asked = useAsk('branches', (s) => s.list());
  const enter = useEnter();
  const { branches, tables } = asked.state === 'ready' ? asked.value : { branches: [], tables: [] };
  const here = nameOfScope(branch);
  const rows = [
    { name: MAIN, to: '', note: `The real rows of ${tenant}`, depth: 0, color: undefined },
    ...lanesOf(branches).map(({ branch: b, depth }) => ({
      name: b.name,
      to: b.name,
      note: `${plural(b.difference.length, 'row')}. ${endsIn(b)}`,
      depth,
      color: paperOf(branches, b.name),
    })),
  ];
  return (
    <div className="brs">
      <p>Switch branch</p>
      <Scroll>
        {rows.map(({ name, to, note, depth, color }) => (
          <button
            key={name}
            type="button"
            aria-pressed={name === here}
            style={{ '--in': depth, '--c': color } as CSSProperties}
            onClick={() => {
              close();
              enter(to);
            }}
          >
            <i className={color ? 'bdo' : 'bdo no'} />
            <span>
              {name}
              <small>{note}</small>
            </span>
            {name === here && <Sign of="yes" />}
          </button>
        ))}
      </Scroll>
      {tables.length > 0 && (
        <Go className="new" page="branches" rest={['new']} onClick={close}>
          <Sign of="add" />
          New branch
        </Go>
      )}
      <p>
        {tables.length
          ? 'Tables, queries and the schema follow the branch. The rest is the same in all of them.'
          : `${tenant} has nothing to branch from yet.`}
      </p>
    </div>
  );
}
