import type { IconName } from './icon';

/*
 * The icons Studio uses, by what they mean. One icon has one meaning, so a pencil is always "change it"
 * and a bin always "delete it". Add a line here when a new meaning needs one. This file is read in plain
 * Node too, so the component that draws them is in icon.tsx.
 */
export const ICONS = {
  // places
  agents: 'bot',
  approvals: 'inbox',
  runs: 'history',
  tables: 'table-2',
  queries: 'text-search',
  functions: 'square-function',
  schema: 'braces',
  branches: 'git-branch',
  jobs: 'zap',
  backups: 'archive',
  keys: 'key-round',
  people: 'users-round',
  plugins: 'blocks',

  // getting around
  menu: 'menu',
  more: 'ellipsis',
  back: 'chevron-left',
  next: 'chevron-right',
  up: 'arrow-up',
  down: 'arrow-down',
  choose: 'chevrons-up-down',
  close: 'x',
  sidebar: 'panel-left',
  list: 'list',
  cards: 'layout-grid',
  expand: 'maximize-2',
  shrink: 'minimize-2',
  about: 'info',
  warn: 'triangle-alert',
  wait: 'loader-circle',
  find: 'search',

  // doing something
  add: 'plus',
  yes: 'check',
  change: 'pencil-line',
  copy: 'copy',
  compare: 'git-compare',
  pin: 'pin',
  columns: 'columns-3',
  filter: 'list-filter',
  live: 'radio',
  past: 'clock',
  save: 'save',
  run: 'play',
  test: 'flask-conical',
  pause: 'pause',
  light: 'sun',
  dark: 'moon',
  again: 'rotate-ccw',
  undo: 'undo-2',
  remove: 'trash-2',
  revoke: 'ban',
  kill: 'power',

  // what a value is
  rowKey: 'hash',
  text: 'type',
  choice: 'circle-dot',
  money: 'circle-dollar-sign',
  date: 'calendar',
  link: 'link',
  set: 'tag',
  count: 'tally-5',
  rows: 'corner-down-right',
  sealed: 'lock',
  readable: 'eye',

  // what a table is made for
  merge: 'git-merge',
  events: 'chart-line',
  edge: 'waypoints',
  shared: 'users',

  // where a model runs
  cloud: 'server',
  ownMachine: 'ollama',
} as const satisfies Record<string, IconName>;
export type Meaning = keyof typeof ICONS;
