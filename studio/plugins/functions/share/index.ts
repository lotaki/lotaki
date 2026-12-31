export * from './dtl';
export * from './known';
export * from './library';

/** A call, and what has to come out of it. Both are written in DTL. */
export type Test = { call: string; gives: string };
/** One of your functions, the way you write it. */
export type Mine = { name: string; text: string; tests: Test[] };
export type Version = { text: string; by: string; when: string };
/** One that's kept, and what uses it. */
export type Kept = Mine & {
  /** Your code brings it along, or somebody made it here. */
  from: 'code' | 'here';
  /** Your other functions that call it. */
  usedBy: string[];
  /** The newest first. Your code keeps its own. */
  versions: Version[];
};
/** What came out of a call. */
export type Outcome =
  /** `loose` when you can't write it down so that it's the same again. */
  | { value: string; type: string; loose?: true; why?: undefined }
  /** It stopped, or this example can't do it, or the call isn't right. */
  | { value?: undefined; why: string; kind: 'stopped' | 'later' | 'mistake' };
/** What there is to look at. */
export type Functions = {
  /** Yours. */
  functions: Kept[];
  /** What comes with DTL and can be tried here. */
  runs: string[];
  /** What time it always is in here, if the clock stands still. */
  stands?: string;
};
/** Whether a test came out the way it says, and what it gave. */
export type Checked = { right: boolean; gave: Outcome };
