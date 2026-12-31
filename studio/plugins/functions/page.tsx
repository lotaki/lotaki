'use client';

import {
  Answer,
  Badge,
  Confirm,
  DeckLink,
  DeckList,
  Divider,
  Editor,
  IconButton,
  Sign,
  useAsk,
  useFind,
  useInView,
  useKeptSize,
  useRoom,
  useStudio,
  useTabs,
} from '@lotaki/studio/ui';
import { CodeText } from '@lotaki/studio/plugins/queries/pieces';
import { Fragment, useMemo, useState, type CSSProperties, type ReactNode } from 'react';
import { NEW } from './drafts';
import './functions.css';
import { MARKS } from './marks';
import { BuiltInPage } from './reference';
import { aboutOf, BUILT_IN, FAMILIES, suggest, type Functions as All, type Kept, type Mistake } from './share';
import { useOutcome, useSheet, type OpenFunction } from './sheet';
import { Stands, Try } from './try';
import { Under } from './under';

/** The address goes on with the name of a function, yours or one that comes with DTL, or with "new". */
export default function FunctionsPage() {
  const list = useAsk('functions', (s) => s.list());
  return <Answer of={list} shape="page">{(all) => <Functions {...all} />}</Answer>;
}

/** With a button for the name you probably meant, which says it all, so the sentence can go. */
const offered = ({ hint, ...mistake }: Mistake) => {
  const better = /^Did you mean "(.+)"\?$/.exec(hint ?? '')?.[1];
  return better ? { ...mistake, better } : { ...mistake, hint };
};

/** How high the text is, and what the rest needs under it. */
const TEXT = { start: 540, range: [120, 900] as [number, number], rest: 200 };
const BLANK: Kept = { name: '', text: '', tests: [], from: 'here', usedBy: [], versions: [] };
/** What a new one starts with. */
const START = `-- What it's for.\nfn name_it(value: string) -> string:\n  value | trim`;
const isNew = (rest: string[]) => rest[0] === NEW;

function Functions({ functions, runs, stands }: All) {
  const { tenant } = useStudio();
  const phone = useRoom() !== 'both';
  const { typed, field } = useFind('function-filter', 'Find a function');
  const { tabs, at, open, close, rename } = useTabs({
    has: ([name]) => name === NEW || BUILT_IN.has(name) || functions.some((f) => f.name === name),
    first: functions[0] ? [functions[0].name] : [],
    isLoose: isNew,
  });
  const [first] = at;
  const builtIn = BUILT_IN.get(first);
  const mine = first === NEW ? { ...BLANK, text: START } : functions.find((f) => f.name === first);
  const f = useSheet({ id: open, kept: mine ?? BLANK, functions, start: START });
  const list = useInView(open);
  const [high, setHigh] = useKeptSize('lotaki-studio-function-height', TEXT.start);
  const [caret, setCaret] = useState([1, 1]);
  const save = async () => {
    if (!mine || !f.canSave) return;
    const { isNew, name } = f;
    if ((await f.save()) && isNew) rename(at, [name]);
  };
  const isFixed = mine?.from === 'code';
  return (
    <Editor
      name="Functions"
      add={{ name: 'New function', rest: [NEW] }}
      back="All functions"
      list={
        <DeckList aria-label="Functions" className="fls" listRef={list} find={field}>
          <List functions={functions} drafts={f.drafts} tenant={tenant} typed={typed} at={first} />
        </DeckList>
      }
      tabs={tabs.map((rest) => ({
        rest,
        name: isNew(rest) ? 'New function' : rest[0],
        isCode: !isNew(rest),
        mark: isNew(rest) || f.drafts[rest[0]] ? 'Not saved yet' : undefined,
      }))}
      open={open}
      onClose={close}
      isChanged={!!mine && f.changed}
      state={builtIn ? 'Built in' : mine && (isFixed ? 'From your code' : f.changed ? 'Not saved yet' : 'Saved')}
      actions={mine && !isFixed && <Actions key={open} f={f} onSave={save} onRemoved={() => close(at)} />}
      about={
        builtIn
          ? 'Comes with DTL, so every tenant has it.'
          : mine && (f.isNew ? 'It gets the name in its text.' : `${aboutOf(mine.text)} ${isFixed ? 'It only changes in your code.' : ''}`)
      }
      facts={
        builtIn
          ? [MARKS[builtIn.mark ?? 'stable'].name]
          : mine && [
              ...(phone ? [] : [`Line ${caret[0]}, column ${caret[1]}`]),
              // what it is, once it can be read
              ...(f.isRight ? [MARKS[f.mark ?? 'stable'].name] : []),
            ]
      }
      keys={[
        { name: 'Ctrl S', key: 's', does: 'Save it', run: save },
        { name: 'Tab', does: 'Fill in the word from the list' },
      ]}
    >
      {mine ? (
        <div className="fnw">
          <div className="fnn" style={{ '--high': `${high}px` } as CSSProperties}>
            <CodeText
              key={open}
              label="The function"
              text={f.text}
              language="dtl"
              suggest={(text, at) => suggest(text, at, f.known)}
              indents
              mistake={f.mistake && offered(f.mistake)}
              isFixed={isFixed}
              onChange={(text) => f.edit({ text })}
              onCaret={(...to) => setCaret(to)}
            />
            <TryMine key={`try ${open}`} f={f} mine={functions.map((f) => f.name)} stands={stands} />
            {!phone && <Divider label="Height of the text" across {...TEXT} value={high} onChange={setHigh} />}
            <Under key={`under ${open}`} f={f} />
          </div>
        </div>
      ) : builtIn ? (
        <BuiltInPage key={open} of={builtIn} canRun={runs.includes(builtIn.name)} stands={stands} />
      ) : (
        <p className="emp">{first ? `There's no function called ${first}.` : 'Open one from the list, or write a new one.'}</p>
      )}
    </Editor>
  );
}

/** Try it, by the text you're writing. */
function TryMine({ f, mine, stands }: { f: OpenFunction; mine: string[]; stands?: string }) {
  const { kept, text, tests, tries, mark } = f;
  const { call } = tries;
  const { outcome, isNow } = useOutcome(tries, { name: kept.name, text });
  const canKeep = kept.from === 'here' && !tests.some((t) => t.call === call);
  return (
    <Try
      tries={tries}
      outcome={outcome}
      isNow={isNow}
      mine={mine}
      onKeep={
        canKeep
          ? () => {
              f.keepAsTest({ call, gives: outcome!.value! });
              f.look(0);
            }
          : undefined
      }
    >
      {mark === 'clock' && <Stands at={stands} />}
    </Try>
  );
}

/** What you can do with one of yours. */
function Actions({ f, onSave, onRemoved }: { f: OpenFunction; onSave: () => void; onRemoved: () => void }) {
  const { usedBy } = f.kept;
  return (
    <>
      {!f.isNew && (
        <Confirm
          label={`Delete ${f.kept.name}`}
          tip="Delete it"
          summary={<Sign of="remove" />}
          title={`Delete ${f.kept.name}`}
          yes={usedBy.length ? undefined : { name: 'Delete it', do: async () => void ((await f.remove()) && onRemoved()) }}
        >
          {usedBy.length
            ? `${usedBy[0]} calls it. Change that one first.`
            : 'None of your other functions calls it. Its versions and tests go with it.'}
        </Confirm>
      )}
      {!f.isNew && f.changed && <IconButton of="undo" label="Undo changes" onClick={f.undo} />}
      <IconButton of="save" label="Save" tip="Save it, Ctrl S" mood={f.saves} disabled={!f.canSave} onClick={onSave} />
    </>
  );
}

/** Yours first, and then what comes with DTL. */
function List({
  functions,
  drafts,
  tenant,
  typed,
  at,
}: {
  functions: Kept[];
  drafts: OpenFunction['drafts'];
  tenant: string;
  typed: string;
  /** The name of the one that's open. */
  at?: string;
}) {
  /** The families you opened or shut yourself. */
  const [picked, setPicked] = useState<Record<string, boolean>>({});
  const has = (...words: string[]) => words.join(' ').toLowerCase().includes(typed);
  const yours = functions.filter((f) => has(f.name, aboutOf(f.text)));
  const own = [
    { title: 'From your code', of: yours.filter((f) => f.from === 'code') },
    { title: `Made in ${tenant}`, of: yours.filter((f) => f.from === 'here'), empty: !typed && 'Nothing yet. Write one with the plus.' },
  ];
  const families = useMemo(
    () =>
      FAMILIES.map(({ name, functions }) => ({
        name,
        of: functions.filter((f) => [f.name, ...(f.also ?? []), f.about].join(' ').toLowerCase().includes(typed)),
      })).filter((f) => f.of.length),
    [typed],
  );
  return (
    <>
      {at === NEW && (
        <ul>
          <DeckLink page="functions" rest={[NEW]} on>
            <Item name="New function" />
            <Badge words="Not saved yet" />
          </DeckLink>
        </ul>
      )}
      {own.map(
        ({ title, of, empty }) =>
          (of.length > 0 || empty) && (
            <section key={title}>
              <h2>{title}</h2>
              <Links
                at={at}
                of={of.map((f) => ({
                  name: f.name,
                  about: typed && aboutOf(f.text),
                  badge: drafts[f.name] && <Badge words="Not saved yet" />,
                }))}
              />
              {!of.length && <p>{empty}</p>}
            </section>
          ),
      )}
      {families.length > 0 && <h2 className="flh">Come with DTL</h2>}
      {families.map(({ name, of }) => {
        const isOut = !!typed || (picked[name] ?? of.some((f) => f.name === at));
        return (
          <section key={name}>
            <button
              type="button"
              className="flf"
              aria-expanded={isOut}
              // what you look for is always out
              disabled={!!typed}
              onClick={() => setPicked({ ...picked, [name]: !isOut })}
            >
              <Sign of="next" />
              <span>{name}</span>
              <small>{of.length}</small>
            </button>
            {isOut && (
              <Links
                at={at}
                of={of.map(({ name, about, mark }) => ({
                  name,
                  about: typed && about,
                  badge: mark && <Badge of={mark === 'clock' ? 'past' : 'again'} words={MARKS[mark].name} />,
                }))}
              />
            )}
          </section>
        );
      })}
      {!yours.length && !families.length && <p role="status">No function has that in its name or in what it does.</p>}
    </>
  );
}
const Links = ({ of, at }: { of: { name: string; about: string; badge?: ReactNode }[]; at?: string }) => (
  <ul>
    {of.map(({ name, about, badge }) => (
      <DeckLink key={name} page="functions" rest={[name]} on={name === at}>
        <Item name={name} about={about} />
        {badge}
      </DeckLink>
    ))}
  </ul>
);
/** What it does only shows while you look for something, because that's what you find it by. */
const Item = ({ name, about }: { name: string; about?: string }) => (
  <span>
    <b>
      {/* a long one goes on after its :: */}
      {name.split(/(?<=::)/).map((part, i) => (
        <Fragment key={i}>
          {part}
          <wbr />
        </Fragment>
      ))}
    </b>
    {about && <small>{about}</small>}
  </span>
);
