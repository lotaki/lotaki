import type { Group } from '@/themes/lotaki/plugin';

/** How the files in `docs/` are grouped, in the order you'd read them. */
export const GROUPS: Group[] = [
  {
    name: 'Queries and agents',
    about: 'How you and your AI agents query, write, and recall data from Lotaki.',
    color: '#86d3c6',
    sheets: ['#17607a', '#2a93a3', '#4fb0b0', '#7cc9bd'],
    pages: [
      ['dx', "What it's like to use, from the first query to a running app."],
      ['languages', 'The two query languages, and where SQL fits in.'],
      ['ai', 'Agents that connect from outside: recall, memory and safety.'],
      ['agents', 'Lotaki starts them, limits them and picks them up after a crash.'],
    ],
  },
  {
    name: 'How it works',
    about: "What's inside the engine, and how you add to it.",
    color: '#f3b65f',
    sheets: ['#e9e4cf', '#f7d18a', '#f3b65f', '#ef9a55'],
    pages: [
      ['design', 'How the engine stores, orders and serves your data.'],
      ['plugins', 'One interface for everything that plugs in, search included.'],
      ['crates', 'How the code is split, down to the server library.'],
      ['scale', 'Growing, surviving a crash, and what you can tune.'],
      ['permissions', 'Who may see or change what, and a record of who looked.'],
      ['merging', 'Tables that several people can change at once, even offline.'],
    ],
  },
  {
    name: 'The exact rules',
    about: 'Exact specifications for storage keys, binary formats, plugins, and query languages.',
    color: '#a9c274',
    sheets: ['#d5dfa4', '#a9c274', '#7ea55c', '#4f7f4c'],
    pages: [
      ['storage-pages', "Everything that's stored: its key, its value and how it's undone."],
      ['format', 'Which bytes a file is made of.'],
      ['plugin-interface', 'What writing a plugin looks like, tried out on paper.'],
      ['spec/access', 'The words and the grammar for permissions.'],
      ['spec/dql', 'What every query means, step by step.'],
      ['spec/dtl', 'What every DTL expression means, with all its functions.'],
    ],
  },
  {
    name: 'The plan',
    about: 'Engineering roadmap, phase verification gates, and edge-case coverage.',
    color: '#ee7d52',
    sheets: ['#ee7d52', '#d9503f', '#c23b43', '#a22a43'],
    pages: [
      ['project-plan', 'Phases, gates, risks and the decisions still open.'],
      ['storage-core-plan', 'The first phase in detail.'],
      ['building', 'Every phase cut into pieces, for agents to build and you to review.'],
      ['cases', 'Every use case and edge case we know of, and the piece that builds it.'],
      ['prototypes/protocol', 'What every prototype has to pass, written before any of them ran.'],
      ['reviews/agents-last-check', 'A last look at the design for agents, and what it left open.'],
    ],
  },
  {
    name: 'Next to fabriq',
    about: 'fabriq is the system Lotaki has to beat, and beat fairly.',
    color: '#e0637c',
    sheets: ['#8f2440', '#5b1d3f'],
    pages: [
      ['fabriq-match', 'Every fabriq feature, and where it goes in Lotaki.'],
      ['benchmarks', 'What gets measured, and how the comparison stays fair.'],
    ],
  },
  {
    name: 'Prototypes',
    label: 'Test results',
    about: 'Engineering spikes and benchmarks backing each core storage and query choice.',
    color: '#7fa8d6',
    sheets: ['#33306b', '#2b4a78', '#1d5872', '#123a4d'],
    pages: [
      ['prototypes/typed', 'Can the Rust compiler check a query, and what does that cost?'],
      ['prototypes/branches', 'Can you branch a whole database without copying it?'],
      ['prototypes/storage-speed', 'Which storage engine should Lotaki sit on, fjall or redb?'],
      ['prototypes/storage-safety', 'Can fjall or redb be trusted with saved data?'],
      ['prototypes/keys', 'Can every run and every person have a key of their own?'],
    ],
  },
];
