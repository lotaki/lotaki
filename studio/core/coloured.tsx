import { coloured, type Language } from './code';

/** Code with its colours, for in a `<code>` or a `<pre>`. */
export const Coloured = ({ text, language }: { text: string; language: Language }) =>
  coloured(text, language).map(({ text: part, look }, i) =>
    look ? (
      <span key={i} className={look}>
        {part}
      </span>
    ) : (
      part
    ),
  );
