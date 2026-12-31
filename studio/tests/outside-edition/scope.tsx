'use client';

import type { ScopeProps } from '@lotaki/studio';
import { Answer, Go, Sign, useAsk, useGoTo, useRest, useStudio } from '@lotaki/studio/ui';
import { fails } from './fails';

export default function Branch(props: ScopeProps) {
  const { branch } = useStudio();
  if (fails('scope')) throw new Error('Crashed on purpose');
  if (props.part === 'list') return <List close={props.close} />;
  return (
    <>
      <Sign of="branches" />
      <span className="sr">Branch </span>
      {branch || 'main'}
    </>
  );
}

function List({ close }: { close: () => void }) {
  const { branch, page } = useStudio();
  const branches = useAsk('slow', (s) => s.branches());
  const goTo = useGoTo();
  const rest = useRest();
  return (
    <div className="brs">
      <Go page="slow" rest={['new']} className="btn" onClick={close}>
        New branch
      </Go>
      <Answer of={branches}>
        {(all) =>
          ['', ...all].map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={name === branch}
              onClick={() => {
                close();
                goTo(page?.id ?? '', rest, { branch: name });
              }}
            >
              <i />
              <span>{name || 'main'}</span>
            </button>
          ))
        }
      </Answer>
    </div>
  );
}
