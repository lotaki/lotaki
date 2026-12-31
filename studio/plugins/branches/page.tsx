'use client';

import {
  Answer,
  Find,
  IconGo,
  Nothing,
  num,
  Segmented,
  Split,
  Title,
  useAsk,
  useFind,
  useGoTo,
  useRest,
  useStudio,
} from '@lotaki/studio/ui';
import { useState, type CSSProperties } from 'react';
import './branches.css';
import { OneBranch, Past } from './detail';
import { BranchMap } from './map';
import { NewBranch } from './new';
import { NEW, type Branches } from './share';
import { lanesOf, noteOf, paperOf } from './words';

/** The address goes on with the name of a branch and the part of it you look at, or with "new". */
export default function BranchesPage() {
  const { tenant } = useStudio();
  const all = useAsk('branches', (s) => s.list());
  return (
    <Answer of={all} shape="page">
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
  const goTo = useGoTo();
  const { branch: here } = useStudio();
  const { branches } = all;
  const { typed, field } = useFind('branches-find', 'Find a branch', 'Find');
  const one = branches.find((b) => b.name === name);
  const [past, setPast] = useState(!!one?.gone);
  // what's open is always in the list next to it
  if (one && !!one.gone !== past) setPast(!!one.gone);

  const open = lanesOf(branches).map((l) => l.branch);
  const gone = branches.filter((b) => b.gone);
  const found = (past ? gone : open).filter((b) => `${b.name} ${b.by}`.toLowerCase().includes(typed));
  const right = () => {
    if (name === NEW) return <NewBranch all={branches} />;
    if (one) return one.gone ? <Past key={name} branch={one} all={branches} /> : <OneBranch key={name} branch={one} all={all} />;
    if (name) return <Nothing of="branches" title={`There's no branch called ${name} here`}>Pick one from the list, or make one.</Nothing>;
    if (!open.length)
      return (
        <Nothing of="branches" title="There are no branches now">
          Making one takes no space until something changes in it, so you can make one for every idea.
        </Nothing>
      );
    return <BranchMap all={all} />;
  };
  return (
    <>
      <Title name="Branches.">
        <IconGo of="add" label="New branch" className="btn go" page="branches" rest={[NEW]} />
      </Title>
      <Split
        label="Branches"
        back="Every branch"
        top={
          <>
            <Find low {...field} />
            <Segmented
              label="Which branches"
              options={[
                <span key="o">
                  Open <small>{num(open.length)}</small>
                </span>,
                <span key="g">
                  Gone <small>{num(gone.length)}</small>
                </span>,
              ]}
              value={Number(past)}
              onPick={(i) => {
                setPast(i === 1);
                if (name) goTo('branches', [], { replace: true });
              }}
            />
          </>
        }
        none={typed ? `Nothing here matches “${field.words}”.` : past ? 'None was merged or thrown away yet.' : 'There are no branches now.'}
        options={found.map((b) => ({
          name: (
            <span className="bnm" style={{ '--c': paperOf(branches, b.name) } as CSSProperties}>
              <i className="bdo" />
              {b.name}
            </span>
          ),
          about: `By ${b.by}${b.parent ? `, from ${b.parent}` : ''}${b.name === here ? ". You're in it" : ''}`,
          ...noteOf(b),
        }))}
        value={found.findIndex((b) => b.name === name)}
        onPick={(i) => goTo('branches', [found[i].name], { replace: !!name })}
      >
        {right()}
      </Split>
    </>
  );
}
