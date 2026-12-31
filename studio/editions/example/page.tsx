'use client';

import { Answer, Title, useAct, useAsk, useService } from '@lotaki/studio/ui';
import './example.css';

export default function Note() {
  const note = useAsk('note', (s) => s.read());
  const service = useService('note');
  const act = useAct();
  return (
    <>
      <Title name="Example page." lead="It comes from the example edition, and so does its data." />
      <Answer of={note}>
        {(text) => (
          <form
            // what you typed goes when the note is changed somewhere else
            key={text}
            onSubmit={(e) => {
              e.preventDefault();
              const typed = String(new FormData(e.currentTarget).get('note'));
              act(() => service.save(typed), 'The note is saved.');
            }}
          >
            <label htmlFor="note">A note for this tenant</label>
            <input id="note" name="note" defaultValue={text} maxLength={120} autoComplete="off" />
            <button className="btn go" type="submit">
              Save
            </button>
          </form>
        )}
      </Answer>
    </>
  );
}
