'use client';

import { Answer, Foot, Go, plural, useAsk, useStudio } from '@lotaki/studio/ui';

/** What Settings says about the notes. */
export default function Notes() {
  const { tenant } = useStudio();
  const note = useAsk('note', (s) => s.read());
  return (
    <>
      <Answer of={note}>
        {(words) => (
          <p className="nt">
            {words ? `The note of ${tenant} has ${plural(words.length, 'letter')}.` : `${tenant} has no note yet.`}
          </p>
        )}
      </Answer>
      <Foot>
        <Go page="note" className="btn">
          Open the note
        </Go>
      </Foot>
    </>
  );
}
