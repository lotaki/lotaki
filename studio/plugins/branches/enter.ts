import { useGoTo, useRest, useStudio } from '@lotaki/studio/ui';
import { MAIN } from './share';

/** Goes to another branch. You stay at the same place unless you name one. '' is main. */
export function useEnter() {
  const { page, branch, say } = useStudio();
  const rest = useRest();
  const goTo = useGoTo();
  return (name: string, to: { page: string; rest: string[] } = { page: page!.id, rest }) => {
    goTo(to.page, to.rest, { branch: name });
    if (name !== branch) say(name ? `You're in ${name} now.` : `You're back on ${MAIN}.`);
  };
}
