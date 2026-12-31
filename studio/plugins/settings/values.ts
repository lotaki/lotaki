import { isFixed, keep, kept, useAsk, useService, useStudio, type Asked } from '@lotaki/studio/ui';
import { useMemo, useSyncExternalStore } from 'react';
import type { Section, Setting } from './points';
import { OPERATOR, type Value } from './share';

/** What's kept in this browser under these names, and again when one of them changes. */
function useKept(names: string[]): Record<string, string> {
  const all = names.join('\n');
  const [subscribe, read] = useMemo(() => {
    const stores = all.split('\n').map((name) => ({ name, ...kept(name) }));
    return [
      (run: () => void) => {
        const stops = stores.map((s) => s.subscribe(run));
        return () => stops.forEach((stop) => stop());
      },
      // words, because React asks if it's still the same
      () => JSON.stringify(Object.fromEntries(stores.map((s) => [s.name, s.read()]))),
    ] as const;
  }, [all]);
  return JSON.parse(useSyncExternalStore(subscribe, read));
}

/** The values of all settings: yours at once, and the others when the server has answered. */
export function useValues(sections: Section[], settings: Setting[]) {
  const { brand, may } = useStudio();
  const tenants = useAsk('settings', (s) => s.list());
  const operator = may(OPERATOR);
  // it would be refused without the right, and then nobody looks at them either
  const servers = useAsk(
    'settings',
    async (s) => (operator ? (await s.server()).values : {}),
    [String(operator)],
  );
  const service = useService('settings');
  const yours = useKept(settings.flatMap((s) => s.keeps ?? []));
  return {
    /** Nothing in it when the server doesn't know this setting. */
    of(setting: Setting): Asked<Value | undefined> {
      if (setting.keeps === undefined) {
        const { group } = sections.find((s) => s.id === setting.in)!;
        const asked = group === 'server' ? servers : tenants;
        return asked.state === 'ready' ? { state: 'ready', value: asked.value[setting.id] } : asked;
      }
      const is = yours[setting.keeps];
      if (isFixed(setting.keeps))
        return { state: 'ready', value: { is, default: '', locked: `${brand.name} decided this for everybody.` } };
      return { state: 'ready', value: { is, default: '', by: is ? 'You' : undefined } };
    },
    async write({ id, keeps }: Setting, to: string | null) {
      if (keeps === undefined) await service.set(id, to);
      else keep(keeps, to ?? '');
    },
  };
}
export type Values = ReturnType<typeof useValues>;
