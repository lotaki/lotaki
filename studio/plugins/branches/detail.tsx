'use client';

import {
  Confirm,
  Detail,
  Facts,
  Foot,
  Go,
  IconButton,
  Note,
  num,
  Part,
  plural,
  Select,
  Sign,
  useAct,
  useGoTo,
  useOnce,
  useRest,
  useService,
  useStudio,
  Views,
} from '@lotaki/studio/ui';
import { PlanSteps } from '@lotaki/studio/plugins/schema/pieces';
import { Db } from '@lotaki/studio/plugins/tables/share';
import { useMemo, type ReactNode } from 'react';
import { Changed, Clashes, QueryChange, QueryClashes } from './difference';
import { useEnter } from './enter';
import { cantComeBack, cantMerge, choiceWords, kidsOf, lostWords, MAIN, nameOfScope, openChoices, waitsFor, type Branch, type Branches } from './share';
import { partsOf, TERMS } from './words';

/** One that was merged or thrown away. */
export function Past({ branch: { name, by, parent, gone, waits, when }, all }: { branch: Branch; all: Branch[] }) {
  const service = useService('branches');
  const act = useOnce();
  const merged = gone === 'Merged';
  const from = all.find((b) => b.name === parent && b.gone);
  return (
    <Detail
      name={name}
      about={`By ${by}, from ${nameOfScope(parent)} ${when}`}
      end={
        <Foot
          actions={
            !merged &&
            !waits && (
              <IconButton
                of="undo"
                className="btn"
                label="Bring it back"
                tip={from ? `${from.name} is gone too` : 'Bring it back'}
                disabled={!!from}
                onClick={() => act(() => service.bringBack(name), `${name} is back.`)}
              />
            )
          }
        >
          <p>{from && !merged ? cantComeBack(from) : gone}</p>
        </Foot>
      }
    >
      <p className="gon">
        {merged
          ? `Merged into ${nameOfScope(parent)}. Its rows are there now, with the names of whoever changed them.`
          : `Thrown away. ${parent ?? 'Main'} never saw any of it.`}
      </p>
    </Detail>
  );
}

const PARTS = ['about', 'choose', 'rows', 'schema', 'queries'] as const;
type PartId = (typeof PARTS)[number];

export function OneBranch({ branch, all }: { branch: Branch; all: Branches }) {
  const [, asked] = useRest();
  const { branch: here } = useStudio();
  const service = useService('branches');
  const act = useAct();
  // for what can happen only once. You can choose for the next row while this one is on its way
  const once = useOnce();
  const goTo = useGoTo();
  const enter = useEnter();
  const { name, by, parent, when, waits: asks, difference, queries, picks, plan, agreed } = branch;
  const other = nameOfScope(parent);
  const [kid] = kidsOf(all.branches, name);
  const open = openChoices(branch);
  const clashes = difference.filter((d) => d.clash);
  const both = queries.filter((q) => q.clash);
  const moved = difference.filter((d) => d.since).length;
  const waits = waitsFor(all.branches, branch);
  const cant = cantMerge(all.branches, branch);
  // the tables as they are on main are enough to write a value down
  const db = useMemo(() => Db.of(all), [all]);

  const counts: Record<PartId, number> = {
    about: 0,
    choose: clashes.length + both.length,
    rows: difference.length,
    schema: plan.length,
    queries: queries.length,
  };
  const names: Record<PartId, string> = {
    about: 'About',
    choose: 'On both sides',
    rows: 'Rows',
    schema: 'Schema',
    queries: 'Queries',
  };
  const parts = PARTS.filter((p) => p !== 'choose' || counts.choose);
  const part = parts.find((p) => p === asked) ?? 'about';
  /** Once it's gone you can't stay in it, so you go to where it came from. */
  const end = async (done: Promise<boolean>) => {
    if ((await done) && here === name) goTo('branches', [name], { branch: parent ?? '' });
  };

  const body: Record<PartId, () => ReactNode> = {
    about: () => <About branch={branch} all={all} db={db} />,
    choose: () => (
      <>
        {!!clashes.length && (
          <Clashes
            db={db}
            clashes={clashes}
            mine={name}
            other={other}
            picks={picks}
            onPick={(d, side) =>
              act(
                () => service.choose(name, d.id, side),
                `${db.tableOf(d.table).one} ${d.name}: ${side === 'each' ? 'both edits stay' : `what ${side === 'mine' ? name : other} has`}.`,
              )
            }
          />
        )}
        {!!both.length && (
          <QueryClashes
            clashes={both}
            mine={name}
            other={other}
            picks={picks}
            onPick={(q, side) =>
              act(() => service.choose(name, q.id, side), `${q.name}: what ${side === 'mine' ? name : other} has.`)
            }
          />
        )}
      </>
    ),
    rows: () =>
      difference.length ? (
        [...new Set(difference.map((d) => d.table))].map((table) => (
          <Changed key={table} db={db} rows={difference.filter((d) => d.table === table)} branch={name} other={other} />
        ))
      ) : (
        <p className="gon">No row is different from {other}.</p>
      ),
    schema: () =>
      plan.length ? (
        <PlanSteps
          steps={plan}
          agreed={agreed}
          onAgree={(yes, words) => act(() => service.agree(name, yes), words)}
          onRemove={({ edit, title }) => act(() => service.takeBack(name, edit), `Took back: ${title}.`)}
        />
      ) : (
        <p className="gon">The schema is the same as in {other}.</p>
      ),
    queries: () =>
      queries.length ? (
        queries.map((q) => <QueryChange key={q.id} query={q} branch={name} other={other} />)
      ) : (
        <p className="gon">The saved queries are the same as in {other}.</p>
      ),
  };

  const lost = lostWords(branch);
  const nothing = !difference.length && !queries.length && !plan.length;
  const foot = () => {
    if (asks) return `It merges when you approve exactly these rows.`;
    if (nothing) return 'Work in it, and what you change shows up here.';
    return cant || `Ready to go into ${other}.`;
  };
  return (
    <Detail
      name={name}
      about={`By ${by}, from ${other} ${when}`}
      top={
        <Views
          label="What to look at"
          options={parts.map((p) => (
            <span key={p} className={p === 'choose' && open ? 'a' : undefined}>
              {names[p]} {counts[p] > 0 && <small>{num(counts[p])}</small>}
            </span>
          ))}
          value={parts.indexOf(part)}
          onPick={(i) => goTo('branches', i ? [name, parts[i]] : [name], { replace: true })}
        />
      }
      end={
        <Foot
          actions={
            <>
              {!asks && (
                <IconButton
                  of="remove"
                  className="btn"
                  label={`Throw away ${name}`}
                  tip={kid ? `${kid.name} was made from it` : 'Throw it away'}
                  disabled={!!kid}
                  onClick={() => end(once(() => service.throwAway(name), `${name} is thrown away.`))}
                />
              )}
              {!asks && moved > 0 && (
                <IconButton
                  of="again"
                  className="btn"
                  label="Bring it up to date"
                  tip={waits ? 'Not yet' : 'Bring it up to date'}
                  disabled={!!waits}
                  onClick={() => once(() => service.refresh(name), `${name} starts from now, with its changes on top.`)}
                />
              )}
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
              {asks ? (
                <Go className="btn go" page="approvals" rest={[name]}>
                  Look at it
                </Go>
              ) : (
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
                          do: () => end(once(() => service.merge(name), `Merged ${name} into ${other}.`)),
                        }
                  }
                >
                  {cant ||
                    `${lost && `${lost} `}${partsOf(branch)} go in at once, or not at all. Every check, unique rule and hook runs again on the result${parent ? '.' : ', and jobs start then, once.'}`}
                </Confirm>
              )}
            </>
          }
        >
          <p>{foot()}</p>
        </Foot>
      }
    >
      {body[part]()}
    </Detail>
  );
}

/** Where it came from, when it goes, and how much is different. */
function About({ branch, all, db }: { branch: Branch; all: Branches; db: Db }) {
  const { name, by, parent, when, from, days, waits: asks, difference, queries, plan } = branch;
  const service = useService('branches');
  const act = useAct();
  const other = nameOfScope(parent);
  const choices = choiceWords(branch);
  const lost = lostWords(branch);
  const moved = difference.filter((d) => d.since).length;
  const kids = kidsOf(all.branches, name);
  const tables = [...new Set(difference.map((d) => d.table))];
  const lines: [part: PartId, name: string, count: string][] = [
    ...tables.map((t): [PartId, string, string] => ['rows', db.tableOf(t).name, plural(difference.filter((d) => d.table === t).length, 'row')]),
    ...(plan.length ? [['schema', 'The schema', plural(plan.length, 'change')] as [PartId, string, string]] : []),
    ...(queries.length ? [['queries', 'Saved queries', `${queries.length} different`] as [PartId, string, string]] : []),
  ];
  return (
    <>
      {asks && (
        <Note of="approvals" asks>
          {by} works in this one and waits for you. Nothing in it changes until you answer.
        </Note>
      )}
      {lost && <Note of="warn">{lost}</Note>}
      {!asks && (moved > 0 || choices) && (
        <Note
          of={choices ? 'warn' : 'about'}
          asks={!!choices}
          action={
            choices && (
              <Go className="btn" page="branches" rest={[name, 'choose']}>
                Choose
              </Go>
            )
          }
        >
          {choices || `${other} has changed ${plural(moved, 'row')} of these since. Bring this branch up to date to see them together.`}
        </Note>
      )}
      <Facts
        className="fcs"
        of={[
          ['Made by', by],
          [
            'Starts from',
            <span key="f">
              {other}, {when}
              <small>LSN {num(from)}</small>
            </span>,
          ],
          ...(parent ? [] : ([[`${MAIN} is at`, `LSN ${num(all.lsn)}`]] as [string, string][])),
          ...(kids.length ? ([['Made from it', kids.map((k) => k.name).join(', ')]] as [string, string][]) : []),
          [
            'Goes away',
            asks ? (
              'When you answer'
            ) : (
              <Select
                key="d"
                label="Goes away"
                value={days === null ? '' : String(days)}
                groups={[
                  {
                    options: TERMS.some((t) => t.value === String(days ?? ''))
                      ? TERMS
                      : [{ value: String(days), name: `In ${days} days` }, ...TERMS],
                  },
                ]}
                onPick={(to) =>
                  act(
                    () => service.keep(name, to ? Number(to) : null),
                    to ? `${name} goes away in ${plural(Number(to), 'day')}.` : `${name} stays until you throw it away.`,
                  )
                }
              />
            ),
          ],
        ]}
      />
      <section>
        <Part name={`Different from ${other}`} />
        {lines.length ? (
          <ul className="dls">
            {lines.map(([part, what, count]) => (
              <li key={what}>
                <Go page="branches" rest={[name, part]}>
                  <span>{what}</span>
                  <small>{count}</small>
                  <Sign of="next" />
                </Go>
              </li>
            ))}
          </ul>
        ) : (
          <p className="mu">Nothing has changed in it yet.</p>
        )}
      </section>
    </>
  );
}
