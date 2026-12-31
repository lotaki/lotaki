'use client';

import { Answer, names, Sign, TextField, useAsk, useService, useStudio, wordsFor } from '@lotaki/studio/ui';
import { useId, useRef, useState } from 'react';
import type { Provider } from './share';

/** Where the calls of the agents go. You can give each one another key, and nobody can read the one it has. */
export default function Providers() {
  const server = useAsk('settings', (s) => s.server());
  return (
    <Answer of={server}>
      {({ providers }) => (
        <>
          {providers.map((p) => (
            <One key={p.id} provider={p} />
          ))}
        </>
      )}
    </Answer>
  );
}

const STATES = { set: 'Its key is set', missing: 'It has no key', none: 'It needs no key' };

function One({ provider: { id, name, key, since, models, hint } }: { provider: Provider }) {
  const { say } = useStudio();
  const service = useService('settings');
  const label = useId();
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [wrong, setWrong] = useState('');
  const close = () => {
    // what had the focus is about to go
    button.current!.focus();
    setOpen(false);
    setWrong('');
  };
  const save = async (form: FormData) => {
    try {
      await service.setKey(id, String(form.get('key')));
      close();
      say(`${name} has a new key.`);
    } catch (error) {
      setWrong(wordsFor(error));
    }
  };
  return (
    <section className="set prv" aria-labelledby={label}>
      <div>
        <h3 id={label}>{name}</h3>
        <p className={names('kst', key === 'missing' && 'no')}>
          <Sign of={key === 'missing' ? 'warn' : 'yes'} />
          {STATES[key]}
          {since && `, ${since}`}
        </p>
      </div>
      {key !== 'none' && (
        <div className="fl">
          <button
            type="button"
            className="btn"
            ref={button}
            aria-expanded={open}
            onClick={() => (open ? close() : setOpen(true))}
          >
            {key === 'set' ? 'Replace the key' : 'Add a key'}
            <span className="sr"> of {name}</span>
          </button>
        </div>
      )}
      {open && (
        <form
          className="kyf"
          onSubmit={(e) => {
            e.preventDefault();
            void save(new FormData(e.currentTarget));
          }}
          onKeyDown={(e) => e.key === 'Escape' && close()}
        >
          <TextField
            id={`${label}-key`}
            label="New key"
            name="key"
            type="password"
            autoFocus
            aria-invalid={!!wrong}
            aria-describedby={`${label}-hint${wrong ? ` ${label}-wrong` : ''}`}
          >
            {wrong && (
              <p className="wrg" role="alert" id={`${label}-wrong`}>
                {wrong}
              </p>
            )}
          </TextField>
          <p id={`${label}-hint`}>
            {key === 'set' && "The old one is gone then. Nobody can read it, so you can't go back to it. "}
            {hint}
          </p>
          <span className="row">
            <button type="submit" className="btn go">
              Save the key
            </button>
            <button type="button" className="btn" onClick={close}>
              Leave it
            </button>
          </span>
        </form>
      )}
      {models.length ? (
        <ul className="prc" aria-label={`Prices of ${name}`}>
          {models.map((m) => (
            <li key={m.name}>
              <code>{m.name}</code>
              <span>{m.price ? `$${m.price} a call` : 'Costs nothing'}</span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="frm">No agent uses a model from here.</p>
      )}
    </section>
  );
}
