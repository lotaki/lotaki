'use client';

import {
  IconButton,
  names,
  Segmented,
  Select,
  Sign,
  useAct,
  useStudio,
  wordsFor,
} from '@lotaki/studio/ui';
import { useEffect, useId, useRef, useState, type CSSProperties } from 'react';
import type { Setting } from './points';
import { choicesOf, isTyped, NONE, phrase, problem, rank, read, type Kind, type Typed, type Value } from './share';

/** Up to this many choices stand next to each other. More of them are in a list. */
const FEW = 3;

/** One setting: its name, what it does, what it is now, and where that comes from. */
export function Row({
  setting,
  value,
  quiet,
  on,
  write,
}: {
  setting: Setting;
  /** Missing when the server doesn't know it. */
  value?: Value;
  /** What's over it says already that you can't change it. */
  quiet: boolean;
  /** The address is for this one. */
  on: boolean;
  write: (to: string | null) => Promise<void>;
}) {
  const { may, tenant, say } = useStudio();
  const act = useAct();
  const { kind, title, about, right, keeps, id } = setting;
  const box = useRef<HTMLDivElement>(null);
  const label = useId();
  /** What you typed and isn't saved. */
  const [draft, setDraft] = useState<string>();
  const [wrong, setWrong] = useState('');
  const [asking, setAsking] = useState<{ to: string | null; why: string; yes: string }>();
  const busy = useRef(false);

  useEffect(() => {
    if (!on) return;
    // the page takes the focus when it opens, so this comes after it
    const frame = requestAnimationFrame(() => {
      box.current!.scrollIntoView({ block: 'center' });
      box.current!.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  }, [on]);

  const now = value ? phrase(kind, value.is) : '';
  const picks = choicesOf(kind);
  const fits = (to: string) => !problem(kind, to, value);
  const only = picks.length > 0 && picks.filter(fits).length < 2;
  const reason = !value
    ? "The server doesn't know this one."
    : (value.locked ??
      (!may(right)
        ? !quiet && `Changing it takes the right called ${right} in ${tenant}.`
        : only && problem(kind, picks.find((p) => !fits(p))!, value)));
  const locked = !value || !!value.locked || !may(right) || only;

  /** For a button that's about to go, and would take the focus with it. */
  const stay = () => box.current!.focus({ preventScroll: true });
  const clear = () => {
    setDraft(undefined);
    setWrong('');
    setAsking(undefined);
  };
  /** Changes it, and tells you with a way back. */
  const save = async (to: string | null) => {
    if (busy.current) return;
    busy.current = true;
    const { is, by } = value!;
    try {
      await write(to);
      clear();
      say(`${title} is now: ${phrase(kind, to ?? value!.default)}.`, 'done', {
        name: 'Undo',
        do: () => void act(() => write(by ? is : null), `${title} is back to: ${phrase(kind, is)}.`),
      });
    } catch (error) {
      setAsking(undefined);
      setWrong(wordsFor(error));
    } finally {
      busy.current = false;
    }
  };
  const change = (to: string | null) => {
    const next = to ?? value!.default;
    if (next === value!.is && to !== null) return clear();
    const asks = setting.asks?.(value!.is, next);
    setWrong('');
    if (asks) setAsking({ to, ...asks });
    else void save(to);
  };
  /** You're done typing. */
  const finish = (typed: Typed) => {
    if (draft === undefined || asking) return;
    const got = read(typed, draft);
    if ('wrong' in got) return setWrong(got.wrong);
    const no = problem(typed, got.value, value);
    if (no) setWrong(no);
    else change(got.value);
  };

  const described = `${label}-from${wrong ? ` ${label}-wrong` : ''}`;
  const control = () => {
    if (locked)
      return (
        <span className="lkd">
          <Sign of="sealed" />
          {now}
        </span>
      );
    if (kind.type === 'switch')
      return (
        <label className="onf">
          <input
            type="checkbox"
            role="switch"
            aria-labelledby={label}
            aria-describedby={described}
            checked={value!.is === 'on'}
            onChange={(e) => change(e.target.checked ? 'on' : 'off')}
          />
          {now}
        </label>
      );
    if (kind.type === 'choice' && picks.length <= FEW)
      return (
        <Segmented
          label={title}
          className={picks.length === FEW ? 'tri' : undefined}
          options={kind.options.map((o) => o.name)}
          value={picks.indexOf(value!.is)}
          disabled={(i) => !fits(picks[i])}
          onPick={(i) => change(picks[i])}
        />
      );
    if (kind.type === 'choice')
      return (
        <Select label={title} value={value!.is} groups={[{ options: kind.options }]} onPick={change} />
      );
    return (
      <input
        type="text"
        className={kind.type === 'words' ? 'long' : undefined}
        aria-labelledby={label}
        aria-describedby={described}
        aria-invalid={!!wrong}
        autoComplete="off"
        placeholder={kind.type === 'words' ? undefined : kind.none}
        value={draft ?? (value!.is === NONE ? '' : now)}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => finish(kind)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') clear();
          if (e.key !== 'Enter') return;
          // or the question that comes up would get this press as well
          e.preventDefault();
          finish(kind);
        }}
      />
    );
  };

  return (
    <div
      ref={box}
      className={names('set', on && 'on')}
      role="group"
      aria-labelledby={label}
      tabIndex={-1}
      data-id={id}
    >
      <div>
        <h3 id={label}>{title}</h3>
        <p>{about}</p>
      </div>
      <div className="fl">{control()}</div>
      {wrong && (
        <p className="wrg" role="alert" id={`${label}-wrong`}>
          {wrong}
        </p>
      )}
      {asking && (
        <Question
          {...asking}
          onYes={() => {
            stay();
            void save(asking.to);
          }}
          onNo={() => {
            stay();
            clear();
          }}
        />
      )}
      {value?.used && <Used {...{ setting, value }} />}
      {value?.line && <Line title={title} words={value.line} isThere={!!value.by} />}
      <p className="frm" id={`${label}-from`}>
        <span>{sentences(setting, value, reason)}</span>
        {value?.by && !locked && (
          <button
            type="button"
            className="lk"
            onClick={() => {
              stay();
              change(null);
            }}
          >
            Put it back<span className="sr">: {title}</span>
          </button>
        )}
        {keeps === undefined && <code className="pfk">{id}</code>}
      </p>
    </div>
  );
}

/** Where the value comes from, and what the server allows. */
function sentences({ kind }: Setting, value: Value | undefined, reason: string | false | undefined) {
  if (!value) return reason;
  const { by, when, least, most, locked } = value;
  if (locked) return by ? `${locked} The default is ${phrase(kind, value.default)}.` : locked;
  const from = by
    ? `${by} changed this${when ? ` ${when}` : ''}. The default is ${phrase(kind, value.default)}.`
    : 'This is the default.';
  const typed = isTyped(kind);
  return [
    from,
    typed && least && `At least ${phrase(kind, least)} on this server.`,
    typed && most && `At most ${phrase(kind, most)} on this server.`,
    reason,
  ]
    .filter(Boolean)
    .join(' ');
}

/** What you'd lose, before you do it. */
function Question({
  why,
  yes,
  onYes,
  onNo,
}: {
  why: string;
  yes: string;
  onYes: () => void;
  onNo: () => void;
}) {
  const no = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    // only when you're still at this setting, and not if you went on to something else
    if (no.current!.closest('.set')!.contains(document.activeElement)) no.current!.focus();
  }, []);
  return (
    <div className="bnt ask">
      <Sign of="warn" />
      <span role="alert">{why}</span>
      <span className="row">
        <button type="button" className="btn" ref={no} onClick={onNo}>
          Leave it
        </button>
        <button type="button" className="btn go" onClick={onYes}>
          {yes}
        </button>
      </span>
    </div>
  );
}

/** The line for lotaki.toml, to take along. */
function Line({ title, words, isThere }: { title: string; words: string; isThere: boolean }) {
  const { say } = useStudio();
  return (
    <div className="lin">
      <span>{isThere ? 'To change it, edit this line:' : 'To change it, add this line with your own value:'}</span>
      <span>
        <code>{words}</code>
        <IconButton
          of="copy"
          label={`Copy the line for ${title}`}
          tip="Copy"
          onClick={async () => {
            try {
              // it's missing altogether on a page without https
              await navigator.clipboard.writeText(words);
              say('The line is copied.');
            } catch {
              say("Your browser didn't allow copying.", 'error');
            }
          }}
        />
      </span>
    </div>
  );
}

/** How much is used now, with a bar when there's a limit. */
function Used({ setting: { kind }, value: { is, used } }: { setting: Setting; value: Value }) {
  const part = rank(kind, used!) / rank(kind, is);
  return (
    <p className="usd">
      {is !== NONE && (
        <span aria-hidden="true" style={{ '--p': Math.min(part, 1) } as CSSProperties} />
      )}
      {phrase({ ...kind, after: undefined } as Kind, used!)}
      {is !== NONE && ` of ${phrase(kind, is)}`} used now
    </p>
  );
}
