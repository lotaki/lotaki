'use client';

import { Coloured, Part, Select, Step, Steps, useAsk, wordsFor, type Tone } from '@lotaki/studio/ui';
import { useState } from 'react';
import { ALL_VERBS, VERBS, type Answer, type Opens, type Verb, type Who } from './share';
import { Links } from './who';

const SAYS: Record<Answer['is'], { word: string; tone: Tone }> = {
  yes: { word: 'Yes.', tone: 'k' },
  no: { word: 'No.', tone: 'n' },
  some: { word: 'Partly.', tone: 'a' },
  depends: { word: 'It depends.', tone: 'a' },
};
const ANY = '';

/** "May Sam change this invoice?", and what decided it. */
export function Ask({ who, tables }: { who: Who; tables: Opens[] }) {
  const [verb, setVerb] = useState<Verb>('read');
  const [table, setTable] = useState(tables[0]?.id);
  const [key, setKey] = useState(ANY);
  if (!table) return null;
  return (
    <section>
      <Part name={who.id === 'you' ? 'May you …' : `May ${who.name} …`} />
      <div className="ask">
        <Select
          label="Do what"
          value={verb}
          groups={[{ options: ALL_VERBS.map((v) => ({ value: v, name: VERBS[v] })) }]}
          onPick={(v) => setVerb(v as Verb)}
        />
        <Select
          label="In which table"
          value={table}
          groups={[{ options: tables.map((t) => ({ value: t.id, name: t.name })) }]}
          onPick={(id) => {
            setTable(id);
            setKey(ANY);
          }}
        />
        <Which key={table} table={table} value={key} onPick={setKey} />
      </div>
      <Said who={who.id} verb={verb} table={table} rowKey={key || undefined} />
    </section>
  );
}

/** Any row of the table, or one of them. */
function Which({ table, value, onPick }: { table: string; value: string; onPick: (key: string) => void }) {
  const rows = useAsk('people', (s) => s.rows(table), [table]);
  return (
    <Select
      label="Which row"
      value={value}
      groups={[
        { options: [{ value: ANY, name: 'any row' }] },
        {
          title: 'One of them',
          options: (rows.state === 'ready' ? rows.value : []).map(({ key, name }) => ({
            value: key,
            name,
            note: name === key ? undefined : key,
          })),
        },
      ]}
      onPick={onPick}
    />
  );
}

function Said({ who, verb, table, rowKey }: { who: string; verb: Verb; table: string; rowKey?: string }) {
  const answer = useAsk('people', (s) => s.why({ who, verb, table, key: rowKey }), [who, verb, table, rowKey ?? '']);
  if (answer.state !== 'ready')
    return (
      <div className="ans" role="status">
        {answer.state === 'failed' && <p>{wordsFor(answer.error)}</p>}
      </div>
    );
  const { is, words, because, others } = answer.value;
  return (
    <div className="ans">
      <p role="status">
        <em className={SAYS[is].tone}>{SAYS[is].word}</em> {words}
      </p>
      <Steps>
        {because.map(({ ok, words, code }) => (
          <Step key={words} color={ok ? '#3f9ea5' : '#ee7d52'} note={code && <code><Coloured text={code} language="rules" /></code>}>
            {words}
          </Step>
        ))}
      </Steps>
      {others.length > 0 && (
        <>
          <p className="mu">Who else can</p>
          <Links whos={others} />
        </>
      )}
    </div>
  );
}
