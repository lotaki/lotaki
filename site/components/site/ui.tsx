'use client';

import { useEffect, useRef, type ComponentProps, type ReactNode } from 'react';
import { coloured, type Language } from './code';
import { Icon, type IconName } from './icon';
import { toggleMotion } from './paper/stage';
import { useMotion } from './paper/relief';

export const num = (n: number) => n.toLocaleString('en-US');
export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;

/** Runs on a timer while motion is on and the page is in front. */
export function useEvery(ms: number, run: () => void, on = true) {
  const latest = useRef(run);
  const motion = useMotion();
  useEffect(() => {
    latest.current = run;
  });
  useEffect(() => {
    if (!on || !motion) return;
    const timer = setInterval(() => !document.hidden && latest.current(), ms);
    return () => clearInterval(timer);
  }, [ms, on, motion]);
}

/** Text with <b>, <i> and <u> in it, for code. Only for text written here, never for what someone typed. */
export function Marked({ text }: { text: string }) {
  return text.split(/(<b>.*?<\/b>|<i>.*?<\/i>|<u>.*?<\/u>)/s).map((part, i) => {
    const tag = /^<([biu])>(.*)<\/\1>$/s.exec(part);
    if (!tag) return part;
    const Tag = tag[1] as 'b' | 'i' | 'u';
    return <Tag key={i}>{tag[2]}</Tag>;
  });
}

/** Code highlighted with Studio's colour tokens. */
export function Coloured({ text, language }: { text: string; language: Language }) {
  return coloured(text, language).map(({ text: part, look }, i) =>
    look ? (
      <span key={i} className={look}>
        {part}
      </span>
    ) : (
      part
    ),
  );
}

/** Code you can scroll with the keyboard. */
export function Code({
  label,
  text,
  lang,
  ...rest
}: { label: string; text: string; lang?: Language } & Omit<
  ComponentProps<'pre'>,
  'aria-label' | 'children'
>) {
  return (
    <pre tabIndex={0} role="group" aria-label={label} {...rest}>
      <code>{lang ? <Coloured text={text} language={lang} /> : <Marked text={text} />}</code>
    </pre>
  );
}

export type Tone = 'k' | 'a' | 'n' | 'mu';
export type Option = { name: ReactNode; note?: ReactNode; tone?: Tone };

/** A list to pick one thing from, with a word about each on the right. */
export function Options({
  label,
  options,
  value,
  onPick,
}: {
  label: string;
  options: Option[];
  value: number;
  onPick: (i: number) => void;
}) {
  return (
    <div className="try" role="group" aria-label={label}>
      {options.map((o, i) => (
        <button key={i} type="button" aria-pressed={i === value} onClick={() => onPick(i)}>
          <span>{o.name}</span>
          {o.note !== undefined && <em className={o.tone}>{o.note}</em>}
        </button>
      ))}
    </div>
  );
}

/** Choices side by side. */
export function Segmented({
  label,
  options,
  value,
  onPick,
  className = '',
}: {
  label: string;
  options: ReactNode[];
  value: number;
  onPick: (i: number) => void;
  className?: string;
}) {
  return (
    <div className={`sg ${className}`} role="group" aria-label={label}>
      {options.map((o, i) => (
        <button
          key={i}
          type="button"
          aria-pressed={i === value}
          onClick={() => onPick(i)}
        >
          {o}
        </button>
      ))}
    </div>
  );
}

export function Cells({ cells }: { cells: [icon: IconName, title: string, text: string][] }) {
  return (
    <ul className="cells">
      {cells.map(([icon, title, text]) => (
        <li key={title}>
          <span className="ic">
            <Icon name={icon} />
          </span>
          <h3>{title}</h3>
          <p>{text}</p>
        </li>
      ))}
    </ul>
  );
}

export function Trio({ items }: { items: [icon: IconName, text: ReactNode][] }) {
  return (
    <ul className="trio">
      {items.map(([icon, text]) => (
        <li key={icon}>
          <Icon name={icon} />
          <span>{text}</span>
        </li>
      ))}
    </ul>
  );
}

/** Pauses every relief and every demo that runs by itself. Hidden when the reader already asked for less motion. */
export function MotionButton({ className = '' }: { className?: string }) {
  const on = useMotion();
  return (
    <button
      type="button"
      className={`mo ${className}`}
      onClick={toggleMotion}
    >
      <Icon name={on ? 'pause' : 'play'} />
      <span>{on ? 'Pause motion' : 'Play motion'}</span>
    </button>
  );
}
