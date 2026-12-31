'use client';

import {
  Confirm,
  Go,
  Heading,
  IconButton,
  Note,
  plural,
  Sign,
  useAct,
  useGoTo,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { PlanSteps } from '@lotaki/studio/plugins/schema/pieces';
import { Db } from '@lotaki/studio/plugins/tables/share';
import { useMemo } from 'react';
import { Changed, Clashes } from './difference';
import { useEnter } from './enter';
import {
  cantMerge,
  kidsOf,
  MAIN,
  nameOfScope,
  undecided,
  waitsFor,
  type Branch,
  type Branches,
} from './share';
import { endsIn, partsOf } from './words';

/** One that was merged or thrown away. */
export function Past({ branch: { name, parent, gone, waits } }: { branch: Branch }) {
  const service = useService('branches');
  const act = useAct();
  const merged = gone === 'Merged';
  return (
    <section className="bdt win" aria-label={name}>
      <Heading
        name={name}
        about={
          merged
            ? `Merged into ${nameOfScope(parent)}. Its rows are there now, with the names of whoever changed them.`
            : `Thrown away. ${parent ?? 'Main'} never saw any of it.`
        }
      >
        {!merged && !waits && (
          <IconButton
            of="undo"
            className="btn"
            label="Bring it back"
            onClick={() => act(() => service.bringBack(name), `${name} is back.`)}
          />
        )}
      </Heading>
    </section>
  );
}

export function Detail({ branch, all }: { branch: Branch; all: Branches }) {
  const { branch: here } = useStudio();
  const service = useService('branches');
  const act = useAct();
  const goTo = useGoTo();
  const enter = useEnter();
  const { name, parent, waits: asks, difference, picks, plan, agreed } = branch;
  const other = nameOfScope(parent);
  const [kid] = kidsOf(all.branches, name);
  const open = undecided(branch).length;
  const clashes = difference.filter((d) => d.clash);
  const moved = difference.filter((d) => d.since).length;
  /** Why it can't be merged or brought up to date yet. */
  const waits = waitsFor(all.branches, branch);
  const cant = cantMerge(all.branches, branch);
  // the tables as they are on main are enough to write a value down
  const db = useMemo(() => Db.of(all), [all]);
  /** Once it's gone you can't stay in it, so you go to where it came from. */
  const end = async (done: Promise<boolean>) => {
    if ((await done) && here === name) goTo('branches', [name], { branch: parent ?? '' });
  };

  return (
    <section className="bdt" aria-label={name}>
      <Heading
        name={name}
        about={
          <>
            By {branch.by}, from {other} {branch.when}. {endsIn(branch)}.
            {!asks && (
              <button
                className="lk"
                type="button"
                onClick={() =>
                  branch.days === null
                    ? act(() => service.keep(name, 7), `${name} goes away in 7 days.`)
                    : act(() => service.keep(name, null), `${name} stays until you throw it away.`)
                }
              >
                {branch.days === null ? 'Let it go in 7 days' : 'Keep it'}
              </button>
            )}
          </>
        }
      >
        {here === name ? (
          <IconButton of="back" className="btn" label={`Back to ${MAIN}`} onClick={() => enter('')} />
        ) : (
          <IconButton
            of="change"
            className="btn"
            label="Work in it"
            onClick={() => enter(name, { page: 'branches', rest: [name] })}
          />
        )}
        {!asks && (
          <>
            <Confirm
              label={`Merge into ${other}`}
              summary={<Sign of="merge" />}
              title={`Merge into ${other}`}
              yes={
                cant
                  ? undefined
                  : {
                      name: 'Merge it',
                      className: 'go',
                      do: () => end(act(() => service.merge(name), `Merged ${name} into ${other}.`)),
                    }
              }
            >
              {cant ||
                `${partsOf(branch)} go in at once, or not at all. Every check, unique rule and hook runs again on the result${parent ? '.' : ', and jobs start then, once.'}`}
            </Confirm>
            <IconButton
              of="remove"
              className="btn"
              label={`Throw away ${name}`}
              tip={kid ? `${kid.name} was made from it` : 'Throw it away'}
              disabled={!!kid}
              onClick={() => end(act(() => service.throwAway(name), `${name} is thrown away.`))}
            />
          </>
        )}
      </Heading>

      {asks && (
        <Note
          of="approvals"
          action={
            <Go className="lk" page="approvals" rest={[name]}>
              Look at it
            </Go>
          }
        >
          {branch.by} works in this one and waits for you. It merges when you approve exactly these rows.
        </Note>
      )}
      {!asks && (moved > 0 || waits) && (
        <Note
          of={open ? 'warn' : 'again'}
          asks={open > 0}
          action={
            !waits && (
              <button
                className="lk"
                type="button"
                onClick={() =>
                  act(() => service.refresh(name), `${name} starts from now, with its changes on top.`)
                }
              >
                Bring it up to date
              </button>
            )
          }
        >
          {waits ||
            `${other} has changed ${plural(moved, 'row')} of these since. ${clashes.length ? 'You chose what happens to them.' : ''}`}
        </Note>
      )}

      {plan.length > 0 && (
        <PlanSteps
          steps={plan}
          agreed={agreed}
          onAgree={(yes, words) => act(() => service.agree(name, yes), words)}
          onRemove={({ edit, title }) =>
            act(() => service.takeBack(name, edit), `Took back: ${title}.`)
          }
        />
      )}
      {clashes.length > 0 && (
        <Clashes
          db={db}
          clashes={clashes}
          mine={name}
          other={other}
          picks={picks}
          onPick={(d, side) =>
            act(
              () => service.choose(name, d.id, side),
              `${db.tableOf(d.table).one} ${d.name}: what ${side === 'mine' ? name : other} has.`,
            )
          }
        />
      )}
      {[...new Set(difference.map((d) => d.table))].map((table) => {
        const rows = difference.filter((d) => d.table === table && !d.clash);
        return (
          rows.length > 0 && <Changed key={table} db={db} rows={rows} branch={name} other={other} />
        );
      })}
      {!difference.length && !plan.length && (
        <p className="emp">
          Nothing has changed in it yet. Work in it, and every row and column you change shows up here
          next to what {other} has.
        </p>
      )}
    </section>
  );
}
