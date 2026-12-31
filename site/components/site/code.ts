/** Languages highlighted across the Lotaki site, matching Studio's colour system. */
export type Language = 'rust' | 'ts' | 'python' | 'dql' | 'dtl' | 'sql' | 'rules' | 'toml';
/** Token roles matching Studio: comment, string/value, type/param, keyword/step. */
export type Look = 'no' | 'va' | 'pa' | 'wo';
export type Piece = { text: string; look?: Look };

const words = (all: string) => all.trim().replace(/\s+/g, '|');
/** Matches whole language words, never field accesses or parts of longer identifiers. */
const oneOf = (all: string) => String.raw`(?<![\w.$])(?:${words(all)})(?!\w)`;

const TEXT = String.raw`"(?:\\.|[^"\\\n])*"?`;
const SINGLE = String.raw`'(?:\\.|[^'\\\n])*'?`;
const FILLED = String.raw`"(?:\\.|\{(?:"[^"\n]*"|[^"{}\n])*\}|[^"\\\n])*"?`;
const DASHES = String.raw`--[^\n]*`;
const SLASH_COMMENT = String.raw`\/\/[^\n]*|\/\*[^]*?(?:\*\/|$)`;
const HASH_COMMENT = String.raw`#[^\n]*`;

const DTL: [Look, string][] = [
  ['no', String.raw`${DASHES}|\{-(?:\{-[^]*?-\}|[^])*?(?:-\}|$)`],
  ['va', FILLED],
  [
    'pa',
    String.raw`\$\w+|(?<=(?::|->)\s*)(?:bool|int|float|number|string|array|object|datetime|any)\b(?:\[\])?`,
  ],
  [
    'wo',
    String.raw`${oneOf('else')}|${oneOf(`fn let return if then when match try catch and or not true false null
      query for in raise use record type`)}(?!\s*:[^\S\n]*[^\s])`,
  ],
];

const DTL_IN_IT = 'dtl';

const LANGUAGES: Record<Language, [Look | typeof DTL_IN_IT, string][]> = {
  dtl: DTL,
  rules: [
    ['no', String.raw`\/\/[^\n]*`],
    ...DTL,
    ['va', String.raw`\b\d+(?:\.\d+)?\b`],
    [
      'wo',
      String.raw`(?<=(?:^|\n)\s*)(?:table|role|allow|require|limit|show|level|label|share|belongs|may)\b|${oneOf(`within except has where includes also from with when set of approved by different per unless as to give can`)}`,
    ],
  ],
  rust: [
    ['no', SLASH_COMMENT],
    ['va', String.raw`r#"[^]*?(?:"#|$)|"(?:\\[^]|[^"\\])*"?|'(?:\\[^'\n]+|[^'\\\n])'`],
    ['wo', String.raw`#!?\[[^\]\n]*\]?`],
    [
      'pa',
      String.raw`\b[A-Z]\w*|${oneOf('bool char str u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64')}`,
    ],
    [
      'wo',
      String.raw`(?<!\w)(?:${words(`as async await break const continue crate dyn else enum extern false fn for if impl
        in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where
        while`)})\b`,
    ],
  ],
  ts: [
    ['no', SLASH_COMMENT],
    ['va', String.raw`${TEXT}|${SINGLE}`],
    ['pa', String.raw`\b[A-Z]\w*|${oneOf('string number boolean void unknown any')}`],
    [
      'wo',
      oneOf(`import from export default const let var async await return if else for of in type interface
        new true false null undefined`),
    ],
  ],
  python: [
    ['no', HASH_COMMENT],
    ['va', String.raw`${TEXT}|${SINGLE}`],
    ['wo', String.raw`@\w+`],
    [
      'wo',
      oneOf(`from import async await def return if elif else for in while lambda class with as pass
        and or not is True False None`),
    ],
    ['pa', String.raw`\b[A-Z]\w*|${oneOf('bool int float str list dict set bytes')}`],
  ],
  dql: [
    ['no', DASHES],
    ['va', TEXT],
    [DTL_IN_IT, '`[^`]*`?'],
    ['pa', String.raw`\$\w*`],
    [
      'wo',
      String.raw`(?<=(?:^|[|(\n])\s*)(?:${words(`source insert upsert update delete param given option where filter
        select rename drop compute sheet transform cast dropNulls fillNulls flatten unnestObject nest pivot unpivot
        distinct dedupe sample assert timeBucket gapfill sort limit skip topPerGroup groupBy aggregate histogram
        window lookup join asofJoin crossJoin intersect except merge branch tap callFunction callApp algo asOf
        match near walk with set rows returning`)})\b`,
    ],
    [
      'wo',
      oneOf(`and or not in not_in is is_null is_not_null null true false between like not_like ilike not_ilike
        contains icontains starts_with ends_with istarts_with iends_with asc desc nulls as by on for from every
        over partition order`),
    ],
  ],
  sql: [
    ['no', DASHES],
    ['va', String.raw`${SINGLE}|${TEXT}`],
    [
      'wo',
      oneOf(`SELECT FROM LEFT RIGHT INNER OUTER FULL JOIN ON WHERE AND OR NOT IN IS NULL ORDER BY GROUP
        HAVING LIMIT OFFSET AS ASC DESC INSERT INTO VALUES UPDATE SET DELETE CREATE TABLE INDEX`),
    ],
  ],
  toml: [
    ['no', HASH_COMMENT],
    ['va', String.raw`${TEXT}|${SINGLE}`],
    ['wo', String.raw`(?<=(?:^|\n)\s*)(?:npx|pip|lotaki)\b|--[\w-]+`],
    ['pa', String.raw`(?<=(?:^|\n)\s*)[a-z_][\w-]*(?=\s*=)`],
  ],
};

const SPLIT = new Map(
  Object.entries(LANGUAGES).map(([language, parts]) => [
    language,
    {
      looks: [undefined, ...parts.map(([look]) => look)],
      by: new RegExp(parts.map(([, part]) => `(${part})`).join('|')),
    },
  ]),
);

/** Splits code into typed pieces matching Studio's syntax highlighting. */
export function coloured(text: string, language: Language): Piece[] {
  const { looks, by } = SPLIT.get(language)!;
  return text.split(by).flatMap((part, i) => {
    if (!part) return [];
    const look = looks[i % looks.length];
    return look === DTL_IN_IT ? coloured(part, 'dtl') : [{ text: part, look }];
  });
}
