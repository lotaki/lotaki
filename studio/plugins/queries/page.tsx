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
  Toggle,
  useAsk,
  useFind,
  useInView,
  useKeptSize,
  useRoom,
  useTabs,
} from '@lotaki/studio/ui';
import type { Table } from '@lotaki/studio/plugins/tables/share';
import { useState, type CSSProperties } from 'react';
import { NEW } from './drafts';
import { QueryText } from './editor';
import { QueryFoot } from './foot';
import { Found } from './found';
import './queries.css';
import type { SavedQuery } from './share';
import { useSheet } from './sheet';

/** The address goes on with the name of a query, or with "new" and maybe a text to begin with. */
export default function QueriesPage() {
  const list = useAsk('queries', (s) => s.list());
  return <Answer of={list}>{({ queries, tables }) => <Queries saved={queries} tables={tables} />}</Answer>;
}

/** How high the text is, and what the rest needs under it. */
const TEXT = { start: 236, range: [84, 640] as [number, number], rest: 200 };
const BLANK: SavedQuery = { name: '', about: '', text: '', writes: false, params: {}, usedBy: [] };
const isNew = (rest: string[]) => rest[0] === NEW;

function Queries({ saved, tables }: { saved: SavedQuery[]; tables: Table[] }) {
  const phone = useRoom() !== 'both';
  const { typed, field } = useFind('query-filter', 'Find a query');
  const { tabs, at, open, close, rename } = useTabs({
    has: (rest) => isNew(rest) || saved.some((q) => q.name === rest[0]),
    first: saved[0] ? [saved[0].name] : [],
    isLoose: isNew,
  });
  const [first, text] = at;
  const query =
    first === NEW
      ? { ...BLANK, name: NEW, text: text ?? `source ${tables[0]?.id ?? ''}\n| ` }
      : saved.find((q) => q.name === first);
  // a new one that came with a text is another one than the one you were writing
  const q = useSheet({ id: open, query: query ?? BLANK, saved, tables });
  const list = useInView(open);
  const [high, setHigh] = useKeptSize('lotaki-studio-query-height', TEXT.start);
  const [caret, setCaret] = useState([1, 1]);
  const found = saved.filter((q) => `${q.name} ${q.about}`.toLowerCase().includes(typed));
  const { usedBy } = q.query;
  const shut = (one: string[]) => {
    q.forget(one.join('/'));
    close(one);
  };
  const save = async () => {
    if (q.canSave && (await q.save()) && q.isNew) rename(at, [q.name]);
  };
  return (
    <Editor
      name="Queries"
      lead="Save one and it becomes a tool for your agents too."
      add={{ name: 'New query', rest: [NEW] }}
      back="Saved queries"
      list={
        <DeckList aria-label="Saved queries" className="qls" listRef={list} find={field}>
          <ul>
            {first === NEW && (
              <DeckLink page="queries" rest={at} on>
                <span>
                  <b>New query</b>
                  <small>Not saved yet</small>
                </span>
              </DeckLink>
            )}
            {found.map((one) => (
              <DeckLink key={one.name} page="queries" rest={[one.name]} on={one === query}>
                <span>
                  <b>{one.name}</b>
                  <small>{one.about}</small>
                </span>
                {q.drafts[one.name] && <Badge words="Not saved yet" />}
                {one.writes && <Badge of="change" words="May write" />}
              </DeckLink>
            ))}
          </ul>
          {!found.length && (
            <p role="status">{saved.length ? 'Nothing is called that.' : 'Nothing saved yet.'}</p>
          )}
        </DeckList>
      }
      tabs={tabs.map((rest) => ({
        rest,
        name: isNew(rest) ? 'New query' : rest[0],
        isCode: !isNew(rest),
        mark: isNew(rest) || q.drafts[rest[0]] ? 'Not saved yet' : undefined,
      }))}
      open={open}
      onClose={shut}
      isChanged={q.changed}
      state={query && (q.changed ? 'Not saved yet' : 'Saved')}
      actions={
        query && (
          <>
            {!q.isNew && (
              <Confirm
                // open for one query, it isn't for the next
                key={open}
                label={`Delete ${q.name}`}
                tip="Delete it"
                summary={<Sign of="remove" />}
                title={`Delete ${q.name}`}
                yes={
                  usedBy.length
                    ? undefined
                    : { name: 'Delete it', do: async () => void ((await q.remove()) && shut(at)) }
                }
              >
                {usedBy.length
                  ? `${usedBy[0]} uses it. Take it off that agent's tools first.`
                  : 'No agent uses it. The rows it reads stay as they are.'}
              </Confirm>
            )}
            {q.canUndo && <IconButton of="undo" label="Undo changes" onClick={q.undo} />}
            <IconButton of="save" label="Save" tip="Save it, Ctrl S" mood={q.saves} disabled={!q.canSave} onClick={save} />
            <IconButton
              of="run"
              className={q.run && !q.stale ? 'btn' : 'btn go'}
              label="Run"
              tip="Run it, Ctrl Enter"
              mood={q.run && q.answer.state === 'waiting' ? 'loading' : undefined}
              disabled={!q.ready}
              onClick={q.ask}
            />
          </>
        )
      }
      about={
        query &&
        (q.isNew
          ? 'Agents see it under the name you give it.'
          : `${q.query.about}.${usedBy.length ? ` A tool of ${usedBy.join(' and ')}, so it only changes when you save it.` : ''}`)
      }
      facts={
        query && [
          ...(phone ? [] : [`Line ${caret[0]}, column ${caret[1]}`]),
          q.writes ? 'May write' : 'Only reads',
        ]
      }
      tools={
        query && (
          <span className="qau" data-tip="Saves what you change when you stop typing. A new one needs a name first">
            <Toggle name="Auto save" checked={q.auto} onChange={q.setAuto} />
          </span>
        )
      }
      keys={[
        { name: 'Ctrl Enter', key: 'Enter', does: 'Run it', run: q.ask },
        { name: 'Ctrl S', key: 's', does: 'Save it', run: save },
        { name: 'Tab', does: 'Fill in the word from the list' },
      ]}
    >
      {query ? (
        <div className="qry" style={{ '--high': `${high}px` } as CSSProperties}>
          <QueryText
            key={open}
            text={q.text}
            tables={tables}
            mistake={q.mistake}
            onChange={(text) => q.edit({ text })}
            onCaret={(...to) => setCaret(to)}
          />
          <QueryFoot q={q} />
          {!phone && (
            <Divider label="Height of the text" across {...TEXT} value={high} onChange={setHigh} />
          )}
          <Found q={q} />
        </div>
      ) : (
        <p className="emp">
          {first
            ? `There's no query called ${first}.`
            : saved.length
              ? 'Open one from the list, or write a new one.'
              : 'Write one, and save it when it says what you want.'}
        </p>
      )}
    </Editor>
  );
}
