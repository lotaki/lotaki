'use client';

import { useContext, type CSSProperties, type ReactNode } from 'react';
import { StudioContext } from './context';
import { LIST_FOLDED, LIST_START, LIST_WIDTH } from './first';
import { Sign } from './icon';
import type { Page, Shape } from './index';
import { kept } from './kept';

/*
 * What stands there while something is on its way: grey shapes where its words will be, and one light that
 * goes over all of them. They're in the same boxes as the page itself, so nothing jumps when it comes.
 */

const width = kept(LIST_WIDTH);
const folded = kept(LIST_FOLDED);

/** How wide the words are, in percent. No two lines next to each other are the same. */
const WIDTHS = [62, 44, 76, 53, 68, 38, 58, 82, 47, 65];
const times = (many: number, draw: (i: number) => ReactNode) => Array.from({ length: many }, (_, i) => draw(i));

/** Where words will be. The number picks how wide they are, and `px` is for what always has the same size. */
export const Bar = ({ at = 0, px, high }: { at?: number; px?: number; high?: number }) => (
  <span className="shb" style={{ width: px ?? `${WIDTHS[at % WIDTHS.length]}%`, height: high }} />
);

/** When the last one went away. */
let gone = -Infinity;
/**
 * They all follow one clock, so there's one light and not one for each shape. The shapes take a moment to
 * come up, because most answers are faster. One that takes over from another is there at once.
 */
const inStep = (box: HTMLElement | null) => {
  if (performance.now() - gone < 100) box!.classList.add('now');
  for (const moving of box!.getAnimations({ subtree: true }))
    if ((moving as CSSAnimation).animationName === 'glint') moving.startTime = 0;
  return () => {
    gone = performance.now();
  };
};

const Waiting = ({ className = '', children }: { className?: string; children: ReactNode }) => (
  <div className={`wait ${className}`} ref={inStep}>
    <span className="sr">Loading</span>
    {children}
  </div>
);

/** A name with a line under it on the left, and a word on the right. */
const Line = ({ at }: { at: number }) => (
  <div className="shl">
    <span>
      <Bar at={at} />
      <Bar at={at + 3} />
    </span>
    <Bar px={48} />
  </div>
);
/** The lines of a table, with its head. */
const Lines = ({ many, className }: { many: number; className: string }) => (
  <div className={className}>
    {times(many, (i) => (
      <div className="shx" key={i}>
        {times(5, (j) => (
          <span key={j}>
            <Bar at={i * 3 + j} />
          </span>
        ))}
      </div>
    ))}
  </div>
);
/** A field to find something, and the list under it. */
const List = ({ many }: { many: number }) => (
  <div className="tls">
    <div className="shf">
      <Bar px={84} />
    </div>
    <div className="tll shd">
      {times(many, (i) => (
        <div className="shi" key={i}>
          <Bar at={i} />
          <Bar px={18} />
        </div>
      ))}
    </div>
  </div>
);
/** Settings, or the parts of an agent. */
const Form = () =>
  times(4, (i) => (
    <div className="shl" key={i}>
      <span>
        <Bar at={i + 5} />
        <Bar at={i} />
      </span>
      <span className="shf">
        <Bar at={i + 2} />
      </span>
    </div>
  ));

/** What an editor has open. */
const OPEN: Partial<Record<Shape, () => ReactNode>> = {
  grid: () => (
    <div className="shp">
      <div className="shi">
        <Bar px={220} />
        <Bar px={84} />
      </div>
      <Lines many={24} className="shg shd" />
    </div>
  ),
  code: () => (
    <div className="shp">
      <div className="shc">{times(5, (i) => <Bar key={i} at={i + 4} />)}</div>
      <Lines many={8} className="shg shd" />
    </div>
  ),
  map: () => (
    <div className="shm">
      {times(3, (i) => (
        <div key={i}>
          {times([7, 1, 5][i], (j) => (
            <div className="shf" key={j}>
              <Bar at={i * 7 + j} />
            </div>
          ))}
        </div>
      ))}
    </div>
  ),
  form: () => (
    <div className="shp">
      <Form />
    </div>
  ),
};

function EditorShape({ name, children }: { name: string; children: ReactNode }) {
  const list = `${width.use() || LIST_START}px`;
  return (
    <div
      className="edr"
      style={{ '--list': list } as CSSProperties}
      data-folded={folded.use() === 'yes' || undefined}
      // core/first.ts was here before
      suppressHydrationWarning
    >
      <div className="edh">
        <div className="edc">
          <span className="tlb">
            <Sign of="list" />
            <span>{name}</span>
          </span>
        </div>
        <span className="sht">
          <Bar px={72} />
        </span>
      </div>
      <div className="edb" data-room="list">
        <List many={24} />
        <span className="shv" />
        <div className="edm">{children}</div>
      </div>
      <div className="sts">
        <Bar px={180} />
        <Bar px={64} />
      </div>
    </div>
  );
}

/** A list with a box next to it, and what's above the list. */
const Split = ({ fields }: { fields: number }) => (
  <div className="spl">
    <div className="spt">
      {times(fields, (i) => (
        <div className="shf" key={i}>
          <Bar px={60} />
        </div>
      ))}
      <div className="bx shd">{times(9, (i) => <Line key={i} at={i} />)}</div>
    </div>
    <div className="win nth" />
  </div>
);

const BODY: Partial<Record<Shape, () => ReactNode>> = {
  rows: () => <Lines many={5} className="win" />,
  split: () => <Split fields={1} />,
  choice: () => <Split fields={2} />,
  list: () => <Split fields={0} />,
  cards: () => (
    <div className="shk">
      <div className="shf">
        <Bar px={160} />
      </div>
      {times(3, (i) => (
        <div className="win" key={i}>
          <Bar px={230} high={132} />
          <Bar at={i} />
          <Bar at={i + 1} />
          <Bar at={i + 5} />
        </div>
      ))}
    </div>
  ),
  deck: () => (
    <div className="sds">
      <div className="sdk">
        <List many={11} />
        <div className="win">
          <Form />
        </div>
      </div>
    </div>
  ),
};

/** Something on its way, in the shape it will have. Without one it's a few lines of words. */
export function Shimmer({ shape }: { shape?: Shape }) {
  const body = shape && (BODY[shape] ?? OPEN[shape]);
  if (body) return <Waiting className="shz">{body()}</Waiting>;
  return <Waiting className="emp">{times(3, (i) => <Bar key={i} at={i} />)}</Waiting>;
}

/** A whole page on its way. Its name is there from the start, because that much is known. */
export function PageShape({ page: { title, lead, makes, shape = 'rows' }, rest }: { page: Page; rest: string[] }) {
  const now = typeof shape === 'function' ? shape(rest) : shape;
  const open = OPEN[now];
  return (
    <Waiting className="shz">
      <div className={open ? 'hd1 shn' : 'hd1'}>
        <h1>
          {title}.<span> {lead ?? <Bar px={260} high={16} />}</span>
        </h1>
        {makes && <span className="shq" />}
      </div>
      {open ? <EditorShape name={title}>{open()}</EditorShape> : BODY[now]!()}
    </Waiting>
  );
}

/** The page you're on, while what it asked for is on its way. */
export function PageShimmer() {
  const { page, rest } = useContext(StudioContext);
  return <PageShape page={page!} rest={rest} />;
}
