import type { CSSProperties } from 'react';
import type { Brand, Drawing } from './index';
import { ICONS, type Meaning } from './signs';
import { names } from './words';

/** Every icon in public/icons.svg. */
export type IconName =
  | 'table-2'
  | 'square-function'
  | 'history'
  | 'search'
  | 'chart-scatter'
  | 'waypoints'
  | 'radio'
  | 'git-merge'
  | 'undo-2'
  | 'rotate-ccw'
  | 'check'
  | 'pause'
  | 'sun'
  | 'moon'
  | 'play'
  | 'save'
  | 'zap-off'
  | 'ticket'
  | 'receipt'
  | 'users'
  | 'plus'
  | 'server'
  | 'file-text'
  | 'chart-line'
  | 'map-pin'
  | 'file-pen'
  | 'folder'
  | 'hard-drive'
  | 'repeat'
  | 'git-branch'
  | 'eye'
  | 'flask-conical'
  | 'fingerprint-pattern'
  | 'pencil-line'
  | 'list-checks'
  | 'shield-check'
  | 'bot'
  | 'key-round'
  | 'archive'
  | 'clock'
  | 'menu'
  | 'chevron-right'
  | 'lock'
  | 'triangle-alert'
  | 'user'
  | 'zap'
  | 'database'
  | 'typescript'
  | 'react'
  | 'modelcontextprotocol'
  | 'github'
  | 'rust'
  | 'ollama'
  | 'chevrons-up-down'
  | 'arrow-up'
  | 'arrow-down'
  | 'columns-3'
  | 'x'
  | 'hash'
  | 'type'
  | 'calendar'
  | 'link'
  | 'circle-dot'
  | 'list-filter'
  | 'panel-left'
  | 'copy'
  | 'trash-2'
  | 'pin'
  | 'power'
  | 'inbox'
  | 'braces'
  | 'ban'
  | 'circle-dollar-sign'
  | 'text-search'
  | 'chevron-left'
  | 'list'
  | 'maximize-2'
  | 'minimize-2'
  | 'info'
  | 'tally-5'
  | 'tag'
  | 'corner-down-right'
  | 'ellipsis'
  | 'loader-circle'
  | 'users-round'
  | 'blocks'
  | 'layout-grid'
  | 'git-compare';

const isMeaning = (name: string): name is Meaning => Object.hasOwn(ICONS, name);

/**
 * How the lines of an icon move. `run` sends a piece of line around them and `shimmer` a light, both for as
 * long as it takes. `pulse` sends them outwards. `draw` puts them down once, and `shake` does that and
 * then says no.
 */
export type Moves = 'run' | 'shimmer' | 'pulse' | 'draw' | 'shake';
/** What's going on, each with how the lines move and what colour they get. */
export const MOODS = {
  loading: { moves: 'run', color: 'var(--water)' },
  thinking: { moves: 'shimmer', color: 'var(--ink)' },
  live: { moves: 'pulse', color: 'var(--water)' },
  done: { moves: 'draw', color: 'var(--water)' },
  warning: { moves: 'draw', color: 'var(--sand)' },
  error: { moves: 'shake', color: 'var(--clay)' },
} as const satisfies Record<string, { moves: Moves; color: string }>;
export type Mood = keyof typeof MOODS;

export type Moving = {
  /** What's going on. It picks how the lines move and their colour. */
  mood?: Mood;
  /** Moves them another way than the mood does, or without one. */
  moves?: Moves;
  /** Any CSS colour, for the lines that move. */
  color?: string;
  /** How many seconds one round takes. */
  pace?: number;
};

/** An icon by its own name, by what it means, or drawn by you. Its lines can move, see `Moves`. */
export function Icon({
  name,
  mood,
  moves = mood && MOODS[mood].moves,
  color = mood && MOODS[mood].color,
  pace,
}: { name: IconName | Meaning | Drawing } & Moving) {
  const lines = (className?: string) =>
    typeof name === 'string' ? (
      <use className={className} href={`/icons.svg#${isMeaning(name) ? ICONS[name] : name}`} />
    ) : (
      <path className={names('ln', className)} pathLength={1} d={name.path} />
    );
  return (
    <svg
      className={names('i', moves && 'mvs')}
      aria-hidden="true"
      viewBox="0 0 24 24"
      data-moves={moves}
      style={moves && ({ '--mv': color, '--pace': pace && `${pace}s` } as CSSProperties)}
    >
      {lines()}
      {moves && lines('mvl')}
    </svg>
  );
}
/** The icon for a meaning. A screen uses this one, so the same thing looks the same everywhere. */
export const Sign = ({ of, ...moving }: { of: Meaning } & Moving) => <Icon name={of} {...moving} />;

/** Sheets of cut paper, each lying on the one before it. */
export const Mark = ({ sheets, className }: { sheets: Brand['mark']; className?: string }) => (
  <svg className={className} viewBox="0 0 36 36" aria-hidden="true">
    {sheets.map(([color, shape]) => (
      <path key={shape} fill={color} d={shape} />
    ))}
  </svg>
);

const TENANT_PAPER: Brand['mark'][] = [
  [
    ['#1b6377', 'M3 14C1 6 8 1 17 3s17 1 17 11-4 20-15 20S5 24 3 14z'],
    ['#65b8b4', 'M8 15c-1-6 4-9 10-8s12 2 11 9-4 12-11 12S9 21 8 15z'],
    ['#f3b65f', 'M13 17c0-4 3-5 6-4s6 2 5 5-3 5-6 5-5-3-5-6z'],
  ],
  [
    ['#33306b', 'M4 20C2 10 8 3 18 3s16 6 15 15-7 16-15 15S6 30 4 20z'],
    ['#7a4bb0', 'M9 20c-2-7 3-12 10-11s10 5 9 11-5 9-10 8-8-3-9-8z'],
    ['#8dcfc4', 'M14 21c-1-4 2-6 5-6s5 2 5 5-2 5-5 4-4-1-5-3z'],
  ],
  [
    ['#8f2440', 'M5 11C8 3 16 2 24 4s11 9 9 17-8 13-17 12S1 21 5 11z'],
    ['#e8694c', 'M9 14c2-6 8-7 13-5s8 6 6 11-6 9-12 8-9-8-7-14z'],
    ['#f7d18a', 'M14 17c1-4 4-4 7-3s4 3 3 6-4 4-7 3-4-3-3-6z'],
  ],
];
/** Each tenant has a small pile of paper. It goes by the name, so it's the same every time. */
export const TenantMark = ({ tenant }: { tenant: string }) => {
  const sum = [...tenant].reduce((n, letter) => (n * 30 + letter.codePointAt(0)!) % 9973, 0);
  return <Mark className="tm" sheets={TENANT_PAPER[sum % TENANT_PAPER.length]} />;
};
