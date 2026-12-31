/** What a function depends on besides what goes in, and what that means for where you can use it. */
export const MARKS = {
  stable: {
    name: 'Stable',
    about: 'The same values always give the same answer. So it can go in an index, a stored column and a check too.',
  },
  clock: {
    name: 'Uses the clock',
    about: "Its answer changes with the time. So it can't go in an index, a stored column or a check.",
  },
  random: {
    name: 'Random',
    about: "It gives something else every time. So it can't go in an index, a stored column or a check.",
  },
};
