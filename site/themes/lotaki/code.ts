const KINDS = {
  teal: ['keyword', 'type', 'tag', 'attribute', 'preproc'],
  clay: ['string'],
  sand: ['number', 'boolean', 'constant'],
  mute: ['comment'],
};

const theme = (
  appearance: 'light' | 'dark',
  paper: string,
  ink: string,
  colors: Record<keyof typeof KINDS, string>,
) => ({
  name: `lotaki-${appearance}`,
  appearance,
  style: {
    'editor.background': paper,
    'editor.foreground': ink,
    syntax: Object.fromEntries(
      Object.entries(KINDS).flatMap(([color, kinds]) =>
        kinds.map((kind) => [kind, colors[color as keyof typeof KINDS]]),
      ),
    ),
  },
});

/** Code in the site's colours: teal for the language's own words, clay for text, sand for values. */
export const codeThemes = {
  light: theme('light', '#faf8f2', '#1b1917', {
    teal: '#0b5c52',
    clay: '#a03a22',
    sand: '#7a5410',
    mute: '#6a6459',
  }),
  dark: theme('dark', '#161616', '#f3f1ea', {
    teal: '#86d3c6',
    clay: '#f0a08a',
    sand: '#e9cf98',
    mute: '#a6a49d',
  }),
};
