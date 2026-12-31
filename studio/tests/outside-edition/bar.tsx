'use client';

import { useGoTo, useRest, useStudio } from '@lotaki/studio/ui';

export default function Bar() {
  const { branch, page } = useStudio();
  const goTo = useGoTo();
  const rest = useRest();
  if (!branch) return null;
  return (
    <p id="bar">
      You&apos;re in {branch}.{' '}
      <button className="btn" type="button" onClick={() => goTo(page!.id, rest, { branch: '' })}>
        Leave {branch}
      </button>
    </p>
  );
}
