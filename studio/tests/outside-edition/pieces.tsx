'use client';

import {
  Code,
  flip,
  forget,
  Go,
  IconButton,
  isPlaying,
  keep,
  kept,
  keptNames,
  Menu,
  num,
  Picks,
  Pop,
  Rows,
  Scroll,
  Segmented,
  Select,
  Sign,
  Slider,
  subscribeMotion,
  Title,
  Toggle,
  useEvery,
  useInView,
  useMotion,
  useStudio,
  useTheme,
  type MenuPart,
  type Options,
} from '@lotaki/studio/ui';
import { useEffect, useState } from 'react';

const FEW: Options = [
  {
    title: 'Warm',
    options: [
      { value: 'r', name: 'Red', color: '#d9473f' },
      { value: 'o', name: 'Orange', color: '#ee7d52' },
    ],
  },
  { title: 'Cold', options: [{ value: 'b', name: 'Blue', of: 'text', note: 'sea' }] },
];
const MANY: Options = [
  {
    options: Array.from({ length: 80 }, (_, i) => ({
      value: `${i}`,
      name: `Row ${i}`,
      note: i === 41 ? 'the answer' : undefined,
    })),
  },
];

/** Every shared piece, so the tests can try them without a plugin that's made for something. */
export default function Pieces() {
  const [picked, setPicked] = useState<string[]>([]);
  const [slider, setSlider] = useState(2);
  const [choice, setChoice] = useState(0);
  const [few, setFew] = useState('');
  const [many, setMany] = useState('60');
  const [renaming, setRenaming] = useState(false);
  const [log, setLog] = useState('');
  return (
    <>
      <Title name="Pieces." lead="All of them.">
        <Pop
          label="Pick some"
          summary={<Sign of="columns" />}
          onToggle={(open) => setLog(open ? 'opened' : 'closed')}
        >
          {['One', 'Two'].map((name) => (
            <Toggle
              key={name}
              id={name}
              name={name}
              note={name === 'Two' && 'The second'}
              checked={picked.includes(name)}
              onChange={() => setPicked(flip(picked, name))}
            />
          ))}
        </Pop>
        <Pop label="Another box" tip="Another" className="wide" summary={<Sign of="more" />}>
          <h3>Nothing to pick</h3>
          <p>Only words.</p>
        </Pop>
        <IconButton of="revoke" label="Revoke billing" tip="Revoke" className="far" disabled />
      </Title>
      <Go page="tall" className="bk">
        <Sign of="back" />
        Back
      </Go>
      <p>
        <span className="pfk">unique</span> <span className="lk">Words</span>
      </p>
      <p id="log">{log}</p>
      <p id="picked">{picked.join(', ')}</p>
      <Slider
        id="budget"
        label="Budget"
        range={[1, 5, 1]}
        value={slider}
        format={(n) => `${num(n * 1000)} steps`}
        onChange={setSlider}
      />
      <Segmented
        label="Sides"
        className="tri"
        options={['Left', 'Middle', 'Right']}
        value={choice}
        onPick={setChoice}
        disabled={(i) => i === 1}
      />
      <Segmented label="Two" options={['A', 'B']} value={choice} onPick={setChoice} />
      <Picks
        label="Results"
        className="win"
        options={[{ name: 'First', note: 'fast', tone: 'k' }, { name: 'Second' }]}
        value={choice}
        onPick={setChoice}
      />
      <Picks label="Plain results" options={[{ name: 'Only' }]} value={0} onPick={setChoice} />
      <Code label="Marked code" text={'<b>table</b> ticket <i># note</i> <u>gone</u>'} />
      <Code label="Plain code">select 1</Code>
      <Rows
        label="Rows"
        head={['Name', 'Size']}
        rows={[{ key: 'a', cells: ['A long name for a row', 'A long size for a row'] }]}
      />
      <Moving />
      <Kept />
      <InView />
      <div className="fl">
        <Select label="Color" value={few} groups={FEW} onPick={setFew} onClose={() => setLog('no color')} />
      </div>
      <Select label="Row" className="row" empty="None" value={many} groups={MANY} onPick={setMany} />
      <button className="btn" type="button" onClick={() => setRenaming(true)}>
        Change it here
      </button>
      {renaming && (
        <Select
          startOpen
          label="Again"
          value="r"
          groups={FEW}
          onPick={() => setRenaming(false)}
          onClose={() => setRenaming(false)}
        />
      )}
      <RightClick log={setLog} />
    </>
  );
}

const word = kept('lotaki-studio-word');
/** Something this browser keeps, and a message with a way back. */
function Kept() {
  const { say } = useStudio();
  const now = word.use();
  const [all, setAll] = useState('');
  return (
    <>
      <p id="word">{now}</p>
      <p id="all-kept">{all}</p>
      <button
        className="btn"
        type="button"
        onClick={() => {
          keep('lotaki-studio-word', 'kept');
          setAll(keptNames().join(' '));
          say('The word is kept.', 'done', { name: 'Take it back', do: () => word.write('') });
        }}
      >
        Keep a word
      </button>
      <button
        className="btn"
        type="button"
        onClick={() => {
          forget(keptNames());
          setAll(keptNames().join(' '));
        }}
      >
        Forget the word
      </button>
    </>
  );
}

function Moving() {
  const on = useMotion();
  const theme = useTheme();
  const [ticks, setTicks] = useState(0);
  const [heard, setHeard] = useState('');
  useEvery(50, () => setTicks((n) => n + 1));
  useEvery(50, () => setTicks(-1000), false);
  useEffect(() => subscribeMotion(() => setHeard(isPlaying() ? 'on' : 'off')), []);
  return (
    <>
      <p id="ticks">{ticks}</p>
      <p id="moves">{on ? 'moving' : 'still'}</p>
      <p id="theme">{theme}</p>
      <p id="heard">{heard}</p>
    </>
  );
}

function InView() {
  const [at, setAt] = useState(0);
  const list = useInView(at);
  return (
    <>
      <button className="btn" type="button" onClick={() => setAt(at + 20)}>
        Further down
      </button>
      <div style={{ height: 120, display: 'grid' }}>
        <Scroll ref={list} id="view">
          <ul>
            {Array.from({ length: 50 }, (_, i) => (
              <li key={i} aria-current={i === at || undefined}>
                Item {i}
              </li>
            ))}
          </ul>
        </Scroll>
      </div>
    </>
  );
}

function RightClick({ log }: { log: (words: string) => void }) {
  const [at, setAt] = useState<{ x: number; y: number }>();
  const [ticked, setTicked] = useState(false);
  const parts: MenuPart[] = [
    {
      title: 'This thing',
      note: 'A note',
      items: [
        { of: 'copy', name: 'Copy', keys: 'Ctrl C', do: () => log('copied') },
        { color: '#d9473f', name: 'Red', count: 1200, do: () => log('red') },
        { name: 'Pinned', on: ticked, do: () => setTicked(!ticked) },
      ],
    },
    { items: [{ name: 'Delete', of: 'remove', do: () => log('deleted') }] },
    { title: 'Nothing in it', items: [] },
  ];
  return (
    <div
      id="thing"
      tabIndex={0}
      onContextMenu={(e) => {
        e.preventDefault();
        setAt({ x: e.clientX, y: e.clientY });
      }}
    >
      Right-click me
      {at && (
        <Menu
          label="The thing"
          at={at}
          parts={parts}
          onClose={(back) => {
            setAt(undefined);
            log(back ? 'back' : 'away');
          }}
        />
      )}
    </div>
  );
}
