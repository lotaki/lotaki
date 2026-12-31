'use client';

import { useEffect, useRef, useState } from 'react';
import { Icon } from '../icon';
import { Marked } from '../ui';

/** An error that fixes itself when you take its suggestion. */
export function ErrorDemo() {
  const [fixed, setFixed] = useState(false);
  return (
    <>
      <pre
        className="err"
        tabIndex={0}
        role="group"
        aria-live="polite"
        aria-label="A query and its answer"
      >
        <code>
          <Marked
            text={
              fixed
                ? 'source ticket\n| where <b>status</b> == "open"\n\n<i>1 row</i>\n1041  Can\'t add an admin'
                : '<u>error[LK118]</u>: ticket has no column "statsu"\n  | where statsu == "open"\n          <u>^^^^^^</u>\nDid you mean "status"?'
            }
          />
        </code>
      </pre>
      <button className="btn" type="button" onClick={() => setFixed(!fixed)}>
        <Icon name={fixed ? 'rotate-ccw' : 'check'} />
        {fixed ? 'Break it again' : 'Take the suggestion'}
      </button>
    </>
  );
}

const NEW = [
  'Refund for a second payment',
  'Refund the late fee',
  'Refund in the wrong currency',
  'Refund a duplicate order',
  'Refund still pending',
  'Refund for a cancelled plan',
];

/** Search finds a ticket the moment it's saved, and the index catches up a little later. */
export function SearchDemo() {
  const [indexed, setIndexed] = useState([
    'Refund not showing yet',
    'Refund went to an old card',
    'Partial refund for March',
  ]);
  const [recent, setRecent] = useState<string[]>([]);
  const saved = useRef(0);

  useEffect(() => {
    if (!recent.length) return;
    const timer = setTimeout(() => {
      setIndexed([...recent, ...indexed]);
      setRecent([]);
    }, 6000);
    return () => clearTimeout(timer);
  }, [recent, indexed]);

  return (
    <>
      <p className="mu" role="status">
        &quot;refund&quot; finds {recent.length + indexed.length} tickets
      </p>
      <ul className="found">
        {[...recent, ...indexed].slice(0, 3).map((subject, i) => (
          <li key={i} className={i < recent.length ? 'nw' : undefined}>
            <span>{subject}</span>
            <span>{i < recent.length ? 'Just saved' : 'Indexed'}</span>
          </li>
        ))}
      </ul>
      <button
        className="btn"
        type="button"
        onClick={() => setRecent([NEW[saved.current++ % NEW.length], ...recent])}
      >
        <Icon name="plus" />
        Save a ticket
      </button>
    </>
  );
}
