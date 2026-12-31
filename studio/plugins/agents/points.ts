import type { Panel } from '@lotaki/studio';
import type {
  Agent,
  Answers,
  Case,
  Compared,
  GroupId,
  Kit,
  Look,
  Settings,
  Template,
  TestItem,
  TestRun,
  Usual,
  Version,
  WaitingRun,
} from './share';

export type AgentsService = {
  /** Every agent, what you can start one from, and what the schema and the server have for them. */
  list: () => Promise<{ agents: Agent[]; templates: Template[]; kit: Kit }>;
  /** Makes one from a template and gives back its name. */
  make: (template: string) => Promise<string>;
  /** Changes settings. They're kept, and nothing uses them until you say so. */
  change: (uid: number, settings: Partial<Settings>) => Promise<void>;
  /** Gives it another name. The old one still leads to it. */
  rename: (uid: number, name: string) => Promise<void>;
  /** Uses the settings from the next run on, and turns a draft on. Only for an agent made in Studio. */
  use: (uid: number) => Promise<void>;
  setRunning: (uid: number, running: boolean) => Promise<void>;
  /** Deletes something it remembers. */
  forget: (uid: number, fact: string) => Promise<void>;

  /** Its cases, what you can make one from, and what the code sample asks it. */
  cases: (uid: number) => Promise<{ cases: Case[]; items: TestItem[]; ask: string }>;
  /** Keeps a case, in place of the one with the same id. */
  saveCase: (uid: number, one: Case) => Promise<void>;
  dropCase: (uid: number, id: string) => Promise<void>;
  /** Tries what you have now, in a copy that's thrown away. The answers are what you said to the steps that asked. */
  test: (uid: number, item: string, answers: Answers) => Promise<TestRun>;
  /** Tries every case, with what you have now and with the version that runs. */
  compare: (uid: number) => Promise<Compared>;

  /** Every version that was ever in use, the oldest first. */
  versions: (uid: number) => Promise<Version[]>;
  /** Puts the settings of a version in the draft. Limits that are lower now stay as they are. */
  goBack: (uid: number, version: number) => Promise<void>;
  /** The runs that wait for a person. */
  waiting: (uid: number) => Promise<WaitingRun[]>;
  /** Whether a run that waits goes on with the next version. */
  move: (uid: number, run: string, moves: boolean) => Promise<void>;
  /** What the runs of the last seven days used, if there were any. */
  usual: (uid: number) => Promise<Usual | null>;
};

/** What the screen of a part gets. */
export type PartProps = {
  agent: Agent;
  /** Changes settings. They're kept at once, and nothing uses them until they go live. */
  edit: (settings: Partial<Settings>) => void;
};
/** A part of the agent builder. In the list it's with the others of its group. */
export type AgentPart = Panel<PartProps> & {
  group: GroupId;
  /** The square in the list. */
  color: string;
  /** After its name in the heading, as one sentence. */
  lead: string;
  /** Under the picture of the agent. */
  caption: string;
  /** A few words for the list. */
  summary: (kit: Kit, agent: Agent) => string;
  /** The square is only an outline, because there's nothing in it. */
  empty?: (kit: Kit, agent: Agent) => boolean;
  /** What to look at while you build. */
  checks?: Look[];
  /** It has the whole editor, without the picture and without the checks under it. */
  whole?: boolean;
};

declare module '@lotaki/studio' {
  interface Services {
    agents: AgentsService;
  }
  interface Points {
    'agents/part': AgentPart;
  }
}
