'use client';

import { Coloured, names, Scroll, Sign, useRoom, type Language } from '@lotaki/studio/ui';
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from 'react';
import './text.css';

/** How high a line is, and the space over the first one. The styles have the same numbers. */
const LINE = 23;
const OVER = 14;
/** The same for the list with what could come next. A finger needs more. */
const OPTION = { mouse: 34, finger: 44 };

/** What's wrong with a text. `better` is what you probably meant, and a button puts it there. */
export type Mistake = { at: number; length: number; message: string; hint?: string; better?: string };
export type Suggestion = { word: string; note: string };

/**
 * A text in a language of its own, with its colours and line numbers, what could come next, and what's
 * wrong right behind the line it's in.
 */
export function CodeText({
  label,
  text,
  language,
  suggest,
  goesOn,
  indents,
  mistake,
  isFixed,
  onChange,
  onCaret,
}: {
  label: string;
  text: string;
  /** The one its colours are for. */
  language: Language;
  /** What could go where you are, and where the word you're in starts. */
  suggest: (text: string, at: number) => { from: number; words: Suggestion[] };
  /** After a word you picked comes a space, and then what could follow it. */
  goesOn?: boolean;
  /** A new line starts where the one before did, or further in after a : or an arrow. */
  indents?: boolean;
  mistake?: Mistake;
  /** You can only read it. */
  isFixed?: boolean;
  onChange: (text: string) => void;
  /** Where you are in it, both from 1. */
  onCaret: (line: number, column: number) => void;
}) {
  const id = useId();
  const phone = useRoom() !== 'both';
  const option = phone ? OPTION.finger : OPTION.mouse;
  const field = useRef<HTMLTextAreaElement>(null);
  const [at, setAt] = useState<number | null>(null);
  const [pick, setPick] = useState(0);
  const [line, setLine] = useState(1);
  const [spot, setSpot] = useState<CSSProperties>();
  const box = useRef<HTMLDivElement>(null);
  const why = useRef<HTMLParagraphElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const watch = new ResizeObserver(([{ target }]) => setWidth(target.clientWidth));
    watch.observe(box.current!);
    return () => watch.disconnect();
  }, []);
  const help = at === null ? null : suggest(text, at);
  const words = help?.words ?? [];
  const from = help?.from ?? 0;
  // the list stays with its word, over it when there's no room under it
  useEffect(() => {
    if (!words.length) return;
    const above = text.slice(0, from).split('\n');
    const place = () => {
      const { left, top } = field.current!.getBoundingClientRect();
      const { paddingLeft } = getComputedStyle(field.current!);
      const y = top + OVER + above.length * LINE;
      const high = words.length * option + 10;
      setSpot({
        left: `min(calc(${left}px + ${paddingLeft} - 15px + ${above.at(-1)!.length} * 1ch), 100vw - 270px)`,
        top: y + high > innerHeight - 8 ? y - LINE - high : y + 4,
      });
    };
    place();
    addEventListener('scroll', place, true);
    return () => removeEventListener('scroll', place, true);
  }, [words.length, from, text, option]);
  const move = () => {
    const before = text.slice(0, field.current!.selectionStart).split('\n');
    setLine(before.length);
    onCaret(before.length, before.at(-1)!.length + 1);
  };
  // an undo or a word you picked moves it too
  useLayoutEffect(() => {
    if (document.activeElement === field.current) move();
  }, [text]);
  /** Puts words in a part of the text, the way typing does, so the browser's undo knows about it. */
  const put = (words: string, start: number, end: number) => {
    field.current!.focus();
    field.current!.setSelectionRange(start, end);
    document.execCommand('insertText', false, words);
  };
  const fill = (word: string) => {
    const isLast = !goesOn || word.endsWith('"');
    const space = isLast || /^\s/.test(text.slice(at!)) ? '' : ' ';
    put(word + space, from, at!);
    // or else what comes after it
    if (isLast) setAt(null);
  };
  const onKey = (e: KeyboardEvent) => {
    // Enter takes the word you're putting together on a Japanese or Chinese keyboard
    if (e.nativeEvent.isComposing) return;
    // those are for the whole page
    if (e.ctrlKey || e.metaKey) return setAt(null);
    if (!words.length) {
      if (e.key !== 'Enter' || !indents || isFixed) return;
      e.preventDefault();
      const line = text.slice(0, field.current!.selectionStart).split('\n').at(-1)!;
      const further = /(?::|=>)\s*$/.test(line) ? '  ' : '';
      const { selectionStart, selectionEnd } = field.current!;
      put(`\n${/^ */.exec(line)}${further}`, selectionStart, selectionEnd);
      return;
    }
    const step = {
      ArrowDown: () => setPick((pick + 1) % words.length),
      ArrowUp: () => setPick((pick + words.length - 1) % words.length),
      Enter: () => fill(words[pick].word),
      Tab: () => fill(words[pick].word),
      Escape: () => setAt(null),
    }[e.key];
    // you're leaving the word it's for
    if (/^(?:Home|End|Page)/.test(e.key)) setAt(null);
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    step();
  };
  const lines = text.split('\n');
  /** The line with the mistake. */
  const wrong = mistake ? text.slice(0, mistake.at).split('\n').length : 0;
  const better = mistake?.better;
  // behind its line, or under the text when there's no room for it
  const place = JSON.stringify([mistake, lines[wrong - 1]?.length, width]);
  const [tight, setTight] = useState('');
  useLayoutEffect(() => {
    const { offsetLeft, offsetWidth, parentElement } = why.current!;
    if (parentElement !== box.current && offsetLeft + offsetWidth > box.current!.clientWidth) setTight(place);
  }, [place]);
  const under = phone || tight === place;
  const said = (
    <p
      ref={why}
      id={id}
      className="qms"
      role="status"
      style={{ '--line': wrong - 1, '--col': lines[wrong - 1]?.length } as CSSProperties}
    >
      {mistake && (
        <>
          <Sign of="warn" />
          <span>
            {mistake.message} {mistake.hint && <small>{mistake.hint}</small>}
          </span>
          {better && (
            <button
              type="button"
              onClick={() => {
                put(better, mistake.at, mistake.at + mistake.length);
                setAt(null);
              }}
            >
              Make it {better}
            </button>
          )}
        </>
      )}
    </p>
  );
  return (
    <div className="qed" ref={box}>
      <Scroll>
        <div className="qet">
          <ol aria-hidden="true">
            {lines.map((_, i) => (
              <li key={i} className={names(i + 1 === wrong && 'bad1', i + 1 === line && 'at')}>
                {i + 1}
              </li>
            ))}
          </ol>
          <pre aria-hidden="true">
            <Coloured text={text} language={language} />
            {'\n'}
          </pre>
          {mistake && (
            <pre aria-hidden="true" className="qer">
              {text.slice(0, mistake.at)}
              <u>{text.slice(mistake.at, mistake.at + mistake.length) || ' '}</u>
            </pre>
          )}
          <textarea
            ref={field}
            aria-label={label}
            aria-describedby={id}
            aria-invalid={!!mistake}
            aria-autocomplete="list"
            aria-controls={words.length ? `${id}-list` : undefined}
            aria-activedescendant={words.length ? `${id}-${pick}` : undefined}
            value={text}
            readOnly={isFixed}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            autoComplete="off"
            wrap="off"
            onChange={(e) => {
              onChange(e.target.value);
              setAt(e.target.selectionStart);
              setPick(0);
            }}
            onSelect={move}
            onClick={() => setAt(null)}
            onBlur={() => setAt(null)}
            onKeyDown={onKey}
          />
          {!under && said}
        </div>
      </Scroll>
      {under && said}
      {words.length > 0 && (
        <ul
          id={`${id}-list`}
          className="qsg"
          role="listbox"
          aria-label="What could come here"
          style={{ ...spot, '--option': `${option}px` } as CSSProperties}
        >
          {words.map(({ word, note }, i) => (
            <li
              key={word}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === pick}
              // the text keeps the focus
              onPointerDown={(e) => e.preventDefault()}
              onClick={() => fill(word)}
              onPointerMove={() => setPick(i)}
            >
              <code>{word}</code>
              <small>{note}</small>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
