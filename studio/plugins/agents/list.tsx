'use client';

import { DeckList, Go, names, Sign, useFind, useInView, useStudio } from '@lotaki/studio/ui';
import type { CSSProperties, ReactNode } from 'react';
import { about, GROUPS, type Agent, type Check, type GroupId, type Kit } from './share';

/** The parts in the order they're shown: group by group. */
export function useParts() {
  const parts = useStudio().items('agents/part');
  return Object.keys(GROUPS).flatMap((group) => parts.filter((p) => p.group === group));
}

/** Every part of an agent, each with a few words about what's in it. */
export function PartLinks({
  agent,
  kit,
  parts,
  part: open,
  found,
  children,
}: {
  agent: Agent;
  kit: Kit;
  parts: ReturnType<typeof useParts>;
  /** The one you're at. */
  part?: string;
  /** What the checks found. */
  found: Check[];
  children?: ReactNode;
}) {
  return (
    <>
      {(Object.keys(GROUPS) as GroupId[]).map((group) => (
        <ul key={group} className="pts" aria-label={GROUPS[group]}>
          {parts
            .filter((p) => p.group === group)
            .map(({ id, title, color, summary, empty }) => {
              const check = found.find((c) => c.part === id);
              return (
                <li key={id} className={names(id === open && 'on')}>
                  <Go
                    page="agents"
                    rest={[agent.name, id]}
                    data-part={id}
                    aria-current={id === open ? 'step' : undefined}
                    style={{ '--c': color } as CSSProperties}
                  >
                    <i className={names(empty?.(kit, agent) && 'o')} />
                    <span>{title}</span>
                    {check && (
                      <b className={check.level} data-tip={check.words}>
                        <Sign of={check.level === 'stop' ? 'close' : 'warn'} />
                        <span className="sr">{check.level === 'stop' ? 'Has to be fixed' : 'Worth a look'}</span>
                      </b>
                    )}
                    <small>{summary(kit, agent)}</small>
                  </Go>
                </li>
              );
            })}
        </ul>
      ))}
      {children}
    </>
  );
}

const stateOf = ({ version, running }: Agent) => (!version ? 'Draft' : running ? 'Running' : 'Paused');

/** Every agent, and the parts of the one that's open. */
export function AgentList({
  agents,
  agent: open,
  part,
  children,
}: {
  agents: Agent[];
  agent: Agent;
  /** The part you're at, so another agent opens at the same one. */
  part: string;
  /** The parts. */
  children: ReactNode;
}) {
  const { typed, field } = useFind('agent-list', 'Find an agent', 'Find');
  const list = useInView(open.name);
  const found = agents.filter((a) => `${a.name} ${about(a)}`.toLowerCase().includes(typed));
  const groups = [
    { name: 'In your schema', of: found.filter((a) => a.yours) },
    { name: 'Made in Studio', of: found.filter((a) => !a.yours) },
  ].filter((g) => g.of.length);
  return (
    <DeckList aria-label="Agents" listRef={list} find={field}>
      {groups.map((group) => (
        <div key={group.name}>
          <h2>{group.name}</h2>
          <ul>
            {group.of.map((a) => {
              const isOpen = a.uid === open.uid;
              return [
                <li key={a.uid} className={names('ag', isOpen && 'op')}>
                  <Go page="agents" rest={[a.name, part]} aria-current={isOpen || undefined}>
                    <Sign of="next" />
                    <span>{a.name}</span>
                    <small>{stateOf(a)}</small>
                  </Go>
                </li>,
                isOpen && (
                  <li key="parts" className="tree">
                    <div>{children}</div>
                  </li>
                ),
              ];
            })}
          </ul>
        </div>
      ))}
      {!found.length && <p role="status">No agent is called that.</p>}
    </DeckList>
  );
}
