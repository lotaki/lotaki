'use client';

import {
  Answer,
  Go,
  IconGo,
  useAct,
  useAsk,
  useGoTo,
  useRest,
  useService,
  useStudio,
} from '@lotaki/studio/ui';

export default function Slow() {
  const { page, branch, plugins, turn } = useStudio();
  const answer = useAsk('slow', (s) => s.answer());
  const nobody = useAsk('nobody', async (s) => s);
  const service = useService('slow');
  const act = useAct();
  const goTo = useGoTo();
  const rest = useRest();
  const [word = 'nothing'] = rest;
  const about = useAsk('slow', (s) => s.about(word), [word]);
  return (
    <>
      <h1>{page!.title}</h1>
      <Answer of={answer}>{(words) => <p id="answer">{words}</p>}</Answer>
      <Answer of={nobody}>{() => null}</Answer>
      {about.state === 'ready' && <p id="about">{about.value}</p>}
      <p id="place">{JSON.stringify([branch, ...rest])}</p>
      <p>
        <Go page="keys">Keys are not in this edition</Go>
        <IconGo of="keys" label="Keys are not in this edition" page="keys" />
      </p>
      <p>
        <Go page="slow" className="btn" onClick={(e) => e.preventDefault()}>
          Stopped link
        </Go>
      </p>
      <p>
        <Go page="slow" className="btn" rest={['here']} branch="new-pricing">
          The same in new-pricing
        </Go>
      </p>
      <p>
        <Go page="pieces" className="btn">
          To the pieces
        </Go>
      </p>
      <button className="btn" type="button" onClick={() => goTo('slow', ['a/b', 'c d', '@'])}>
        Go inside
      </button>
      <button
        className="btn"
        type="button"
        onClick={() => goTo('slow', ['next'], { replace: true })}
      >
        Step on
      </button>
      <button
        className="btn"
        type="button"
        onClick={() => goTo('pieces', [], { replace: true, branch: '' })}
      >
        Swap the page
      </button>
      <button
        className="btn"
        type="button"
        onClick={() => act(() => Promise.reject(new Error('No luck')), 'It worked')}
      >
        Fail
      </button>
      <button className="btn" type="button" onClick={() => act(service.decide, 'Decided.')}>
        Decide
      </button>
      <button className="btn" type="button" onClick={() => service.fail()}>
        Sign out
      </button>
      <ul>
        {plugins.map(({ plugin: { id, name }, off }) => (
          <li key={id}>
            <button className="btn" type="button" onClick={() => turn(id, !!off)}>
              {off ? `Turn on ${name}. ${off}` : `Turn off ${name}`}
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
