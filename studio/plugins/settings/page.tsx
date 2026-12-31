'use client';

import type { Plugin } from '@lotaki/studio';
import {
  Answer,
  Deck,
  DeckLink,
  DeckList,
  Heading,
  IconButton,
  Note,
  Shown,
  Title,
  useFind,
  useRest,
  useStudio,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import type { Section, Setting } from './points';
import { Row } from './row';
import { OPERATOR } from './share';
import './settings.css';
import { useValues, type Values } from './values';

/** The address goes on with a section, and then with a setting in it. */
export default function Settings() {
  const { items, may, tenant } = useStudio();
  const [at, one] = useRest();
  const operator = may(OPERATOR);
  const all = items('settings/section');
  const sections = all.filter((s) => s.group !== 'server' || operator);
  // one for a part that isn't in this edition is nowhere
  const settings = items('settings/setting').filter((s) => sections.some((part) => part.id === s.in));
  const values = useValues(sections, settings);
  const section = at ? sections.find((s) => s.id === at) : sections[0];
  return (
    <>
      <Title name="Settings." lead={operator ? `Yours, ${tenant}'s and the server's.` : `Yours, and ${tenant}'s.`} />
      <Deck back="All settings" list={<List {...{ sections, settings, values, section }} />}>
        {section ? (
          <Opened key={section.id} section={section} settings={settings} values={values} one={one} />
        ) : (
          <p className="emp">
            {all.some((s) => s.id === at)
              ? `This part is for the whole server, and it takes the right called ${OPERATOR}.`
              : `Settings has no part called ${at}.`}
          </p>
        )}
      </Deck>
    </>
  );
}

const GROUPS = ['you', 'tenant', 'server'] as const;

/** The parts, or the settings you're looking for. */
function List({
  sections,
  settings,
  values,
  section,
}: {
  sections: Section[];
  settings: Setting[];
  values: Values;
  section?: Section;
}) {
  const { tenant } = useStudio();
  const [, one] = useRest();
  const { typed, field } = useFind('settings-filter', 'Find a setting');
  const [onlyChanged, setOnlyChanged] = useState(false);
  const isChanged = (s: Setting) => {
    const asked = values.of(s);
    return asked.state === 'ready' && !!asked.value?.by;
  };
  const has = (...words: string[]) => words.join(' ').toLowerCase().includes(typed);
  const looking = !!typed || onlyChanged;
  const groups = GROUPS.map((group) => ({
    group,
    lines: sections
      .filter((s) => s.group === group)
      .flatMap((part) => {
        const link = { key: part.id, rest: [part.id], name: part.title, on: part === section, in: '' };
        if (!looking) return link;
        const found = settings
          .filter((s) => s.in === part.id && has(s.title, s.about, s.id, part.title))
          .filter((s) => !onlyChanged || isChanged(s))
          .map((s) => ({
            key: `${part.id}/${s.id}`,
            rest: [part.id, s.id],
            name: s.title,
            on: part === section && s.id === one,
            in: part.title,
          }));
        // a part with a screen of its own has no settings to find
        const whole = part.load && !onlyChanged && has(part.title, part.about);
        return whole ? [link, ...found] : found;
      }),
  })).filter((g) => g.lines.length);
  return (
    <DeckList find={field} aria-label="Settings" className="stl">
      <IconButton
        of="filter"
        label="Changed from the default"
        className="ch"
        aria-pressed={onlyChanged}
        onClick={() => setOnlyChanged(!onlyChanged)}
      />
      {groups.map(({ group, lines }) => (
        <section key={group}>
          <h2>{{ you: 'You', tenant, server: 'This server' }[group]}</h2>
          <ul>
            {lines.map((line) => (
              <DeckLink key={line.key} page="settings" rest={line.rest} on={line.on}>
                <span>
                  {line.name}
                  {line.in && <small>{line.in}</small>}
                </span>
              </DeckLink>
            ))}
          </ul>
        </section>
      ))}
      {!groups.length && (
        <p role="status">{typed ? 'No setting has those words.' : 'Everything is the way it started.'}</p>
      )}
    </DeckList>
  );
}

/** One part, with its settings and a screen of its own if it has one. */
function Opened({
  section,
  settings,
  values,
  one,
}: {
  section: Section & { from: Plugin };
  settings: Setting[];
  values: Values;
  one?: string;
}) {
  const { may, tenant } = useStudio();
  const mine = settings.filter((s) => s.in === section.id);
  const locked = mine.length > 0 && !mine.some((s) => may(s.right));
  return (
    <div className="sdm">
      <Heading name={section.title} about={section.about} />
      {locked && (
        <Note of="sealed">
          You can look at these and not change them. The right you&apos;d need in {tenant} is called{' '}
          {mine[0].right}.
        </Note>
      )}
      {mine.length > 0 && (
        <div className="win">
          {/* they all come in one answer, so the first one says if it's there */}
          <Answer of={values.of(mine[0])} shape="form">
            {() =>
              mine.map((s) => (
                <Answer key={s.id} of={values.of(s)}>
                  {(value) => (
                    <Row
                      setting={s}
                      value={value}
                      quiet={locked}
                      on={s.id === one}
                      write={(to) => values.write(s, to)}
                    />
                  )}
                </Answer>
              ))
            }
          </Answer>
        </div>
      )}
      {section.load && (
        <div className="win">
          <Shown item={{ ...section, load: section.load }} props={{}} />
        </div>
      )}
    </div>
  );
}
