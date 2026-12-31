import type { EnginePlugin } from './share';

export type PluginsService = {
  /** Everything in this build of the server, and what was in an earlier one and left tables behind. */
  list: () => Promise<EnginePlugin[]>;
  /** Picks one of the options of a setting. */
  set: (plugin: string, setting: string, value: number) => Promise<void>;
  /** Lets one that stopped at a change try that change again. */
  retry: (plugin: string) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    plugins: PluginsService;
  }
}
