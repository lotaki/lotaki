'use client';

import { Answer, Go, Title, useAsk, useRest } from '@lotaki/studio/ui';
import '@lotaki/studio/plugins/tables/pieces';
import { useEffect, useRef } from 'react';
import './agents.css';
import { Builder } from './builder';
import { Gallery, Templates, useLooking } from './gallery';
import { NEW, type Agent, type Kit, type Template } from './share';

type Listed = { agents: Agent[]; templates: Template[]; kit: Kit };

/** The address goes on with "new", or with the name of an agent and the part of it you're working on. */
export default function AgentsPage() {
  const list = useAsk('agents', (s) => s.list());
  return <Answer of={list} shape="page">{(listed) => <Agents {...listed} />}</Answer>;
}

function Agents({ agents, templates, kit }: Listed) {
  const [name] = useRest();
  const looking = useLooking();
  const agent = agents.find((a) => a.name === name) ?? agents.find((a) => a.formerly.includes(name));

  // each of these is a screen of its own, so it starts at its top with the focus. In the builder you go
  // from one agent to the next without leaving it
  const screen = agent ? 'builder' : name;
  const before = useRef(screen);
  const box = useRef<HTMLDivElement>(null);
  /** How far down the list you were. */
  const place = useRef(0);
  useEffect(() => {
    if (before.current === screen) return;
    before.current = screen;
    scrollTo({ top: screen === undefined ? place.current : 0, behavior: 'instant' });
    box.current!.focus({ preventScroll: true });
  }, [screen]);
  // the list is the exception: with 100 agents you want to be back where you were in it
  useEffect(() => {
    if (screen !== undefined) return;
    const look = () => {
      place.current = scrollY;
    };
    addEventListener('scroll', look, { passive: true });
    return () => removeEventListener('scroll', look);
  }, [screen]);

  const show = () => {
    if (agent) return <Builder agent={agent} agents={agents} kit={kit} />;
    if (name === NEW) return <Templates templates={templates} kit={kit} />;
    if (!name) return <Gallery agents={agents} templates={templates} kit={kit} looking={looking} />;
    return (
      <>
        <Title name="Agents." lead={`None of them is called ${name}.`} />
        <p className="emp">
          <Go className="lk" page="agents">
            See all of them
          </Go>
        </p>
      </>
    );
  };
  return (
    <div className="ags" ref={box} tabIndex={-1}>
      {show()}
    </div>
  );
}
