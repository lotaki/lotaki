/** What the kinds of columns are called. */
export const TYPES: Record<string, string> = {
  text: 'Text',
  choice: 'Choice',
  money: 'Money',
  date: 'Date',
  link: 'Link',
  set: 'Set of words',
  count: 'Counter',
};
/** One that a plugin brings along goes by its own name. */
export const typeOf = (kind: string) => TYPES[kind] ?? kind;
/** The ones you can add here. */
export const NEW_TYPES = ['text', 'choice', 'money', 'date'] as const;
