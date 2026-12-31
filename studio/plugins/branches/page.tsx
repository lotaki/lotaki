'use client';

import { Answer, Beside, Go, IconGo, Title, useAsk, useRest, useRoom, useStudio } from '@lotaki/studio/ui';
import './branches.css';
import { Detail, Past } from './detail';
import { BranchMap } from './map';
import { NewBranch } from './new';
import { openBranches, type Branches } from './share';

/** The address goes on with the name of a branch, or with "new". */
export default function BranchesPage() {
  const { tenant } = useStudio();
  const all = useAsk('branches', (s) => s.list());
  return (
    <Answer of={all}>
      {(value) =>
        value.tables.length ? (
          <All all={value} />
        ) : (
          <>
            <Title name="Branches." lead={`Nothing in ${tenant} yet.`} />
            <p className="emp">A branch is a copy of your tables, and {tenant} has none.</p>
          </>
        )
      }
    </Answer>
  );
}

function All({ all }: { all: Branches }) {
  const [name] = useRest();
  const room = useRoom();
  const { branches } = all;
  const there = openBranches(branches);
  const isNew = name === 'new';
  const found = name ? branches.find((b) => b.name === name) : there[0];
  return (
    <>
      <Title name="Branches." lead="Copies you can change without touching the real rows.">
        <IconGo of="add" label="New branch" className="btn go" page="branches" rest={['new']} />
      </Title>
      <Beside
        back="Every branch"
        list={<BranchMap all={all} open={isNew || room === 'list' ? undefined : found?.name} />}
      >
        {isNew ? (
          <NewBranch all={branches} />
        ) : found ? (
          found.gone ? (
            <Past branch={found} />
          ) : (
            <Detail key={found.name} branch={found} all={all} />
          )
        ) : (
          name && <p className="emp">There&apos;s no branch called {name} here.</p>
        )}
      </Beside>
      {!name && !there.length && (
        <p className="emp">
          There are no branches now. Making one takes no space until something changes in it, so you
          can make one for every idea.
        </p>
      )}
      {room !== 'open' && there.length < branches.length && (
        <p className="bgn">
          Gone:
          {branches
            .filter((b) => b.gone)
            .map((b) => (
              <Go key={b.name} className="lk" page="branches" rest={[b.name]}>
                {b.name}
              </Go>
            ))}
        </p>
      )}
    </>
  );
}
