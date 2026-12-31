'use client';

import { Answer, useAsk, useStudio } from '@lotaki/studio/ui';

/** What runs here. It's the first thing somebody asks you when you need help. */
export default function About() {
  const { about, brand, plugins } = useStudio();
  const server = useAsk('settings', (s) => s.server());
  return (
    <Answer of={server}>
      {({ version }) => (
        <dl className="abt">
          {[
            ['Version of Lotaki', version],
            ['This Studio', brand.name],
            ['Made of', plugins.map(({ plugin }) => plugin.name).join(', ')],
            ['Connected to', about],
          ].map(([name, words]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{words}</dd>
            </div>
          ))}
        </dl>
      )}
    </Answer>
  );
}
