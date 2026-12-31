'use client';

import {
  Answer,
  Code,
  Detail,
  Facts,
  Find,
  Foot,
  Go,
  IconButton,
  IconGo,
  Nothing,
  Segmented,
  Split,
  Step,
  Steps,
  TextField,
  Title,
  type Tone,
  useAct,
  useAsk,
  useFind,
  useGoTo,
  useRest,
  useService,
  useStudio,
  Views,
} from '@lotaki/studio/ui';
import { useState, type ReactNode } from 'react';
import './plugins.css';
import { ADD, buildWith, VIEW_IDS, VIEWS, type EnginePlugin, type Health, type ViewId } from './share';

const TONES: Record<Health, Tone> = { fine: 'mu', behind: 'a', watching: 'a', stopped: 'n', missing: 'n' };
const MEANS: Record<Health, string> = {
  fine: 'Nothing waits for you.',
  behind: 'It catches up by itself. Nothing is lost.',
  watching: 'It looks and tells, and does nothing else yet.',
  stopped: 'It waits at one change, and keeps everything after it in order.',
  missing: 'You can still read its tables. You can\'t write to them, because its checks wouldn\'t run.',
};

/** The address goes on with the name of a plugin and a part of its page, or with "add". */
export default function PluginsPage() {
  const plugins = useAsk('plugins', (s) => s.list());
  return (
    <>
      <Title name="Plugins." lead="What's built into this server.">
        <IconGo of="add" label="Add a plugin" className="btn go" page="plugins" rest={[ADD]} />
      </Title>
      <Answer of={plugins}>{(all) => <Lists all={all} />}</Answer>
    </>
  );
}

function Lists({ all }: { all: EnginePlugin[] }) {
  const [id, part] = useRest();
  const goTo = useGoTo();
  const { typed, field } = useFind('plugins-find', 'Find a plugin', 'Find');
  const found = all.filter((p) => `${p.id} ${p.about} ${p.crate}`.toLowerCase().includes(typed));
  const one = all.find((p) => p.id === id);
  const view = VIEW_IDS.find((v) => v === part) ?? 'about';
  const right = () => {
    if (id === ADD) return <Adding />;
    if (one) return <OnePlugin key={id} plugin={one} all={all} view={view} />;
    return (
      <Nothing of="plugins" title={id ? `There's no plugin called ${id}` : 'No plugin is open'}>
        Pick one from the list, and you see what it&apos;s for, what it may do and how it&apos;s doing.
      </Nothing>
    );
  };
  return (
    <Split
      label="Plugins"
      back="Every plugin"
      top={<Find low {...field} />}
      none={`No plugin matches “${field.words}”.`}
      options={found.map((p) => ({ name: p.id, about: p.about, note: p.note, tone: TONES[p.health] }))}
      value={found.findIndex((p) => p.id === id)}
      // you stay at the part you were reading
      onPick={(i) => goTo('plugins', [found[i].id, ...(one && part ? [part] : [])], { replace: !!id })}
    >
      {right()}
    </Split>
  );
}

function OnePlugin({ plugin, all, view }: { plugin: EnginePlugin; all: EnginePlugin[]; view: ViewId }) {
  const { id, health, crate, about } = plugin;
  const service = useService('plugins');
  const act = useAct();
  const goTo = useGoTo();
  const PARTS: Record<ViewId, () => ReactNode> = {
    about: () => <About plugin={plugin} all={all} />,
    may: () => <May plugin={plugin} />,
    settings: () => <Settings plugin={plugin} />,
    log: () => (
      <Steps>
        {plugin.log.map(({ when, what, bad }) => (
          <Step key={what} color={bad ? '#ee7d52' : '#3f9ea5'} note={when} tone="mu">
            {what}
          </Step>
        ))}
      </Steps>
    ),
  };
  return (
    <Detail
      name={id}
      about={about}
      top={
        <Views
          label={`What to see of ${id}`}
          options={VIEW_IDS.map((v) => VIEWS[v])}
          value={VIEW_IDS.indexOf(view)}
          onPick={(i) => goTo('plugins', [id, VIEW_IDS[i]], { replace: true })}
        />
      }
      end={
        <Foot
          actions={
            health === 'stopped' && (
              <IconButton
                of="again"
                className="btn go"
                label="Try it again"
                onClick={() => act(() => service.retry(id), `${id} tried again, and carries on.`)}
              />
            )
          }
        >
          <p role="status">
            {plugin.note}. {MEANS[health]}
          </p>
        </Foot>
      }
    >
      {health === 'missing' && (
        <div className="fix">
          <p>Put it back with the next build of your server.</p>
          <Command crate={crate} />
        </div>
      )}
      {PARTS[view]()}
    </Detail>
  );
}

const Links = ({ ids, none }: { ids: string[]; none: string }) =>
  ids.length ? (
    <span className="lks pgl">
      {ids.map((id) => (
        <Go key={id} className="lk" page="plugins" rest={[id]}>
          {id}
        </Go>
      ))}
    </span>
  ) : (
    none
  );

const About = ({ plugin: { id, does, version, data, from, crate, needs }, all }: { plugin: EnginePlugin; all: EnginePlugin[] }) => (
  <>
    <p className="dos">{does}</p>
    <Facts
      className="fcs"
      of={[
        ['Version', version],
        ['Data version', data],
        ['Comes from', from === 'box' ? 'Lotaki itself' : <code key="c">{crate}</code>],
        ['Needs', <Links key="n" ids={needs} none="Nothing else" />],
        ['Needed by', <Links key="b" ids={all.filter((p) => p.needs.includes(id)).map((p) => p.id)} none="Nothing else" />],
      ]}
    />
    <p className="end">
      {from === 'box'
        ? 'It ships with Lotaki, and it uses the same interface as a plugin of yours.'
        : 'It runs inside the server, so you trust it like your own code. Removing one is a command of its own, and it shows what it will delete first.'}
    </p>
  </>
);

const May = ({ plugin: { parts, grants } }: { plugin: EnginePlugin }) => (
  <>
    <Facts
      className="fcs"
      of={[
        ...parts.map(({ at, what, names = [], strong }): [string, ReactNode] => [
          at,
          <span key={at} className={strong ? 'a' : undefined}>
            {names.map((n) => (
              <code key={n}>{n}</code>
            ))}
            {what}.
          </span>,
        ]),
        ...grants.map(({ name, about }): [string, ReactNode] => [
          name,
          <span key={name}>
            <b className="a">You allowed this one by name.</b> {about}
          </span>,
        ]),
      ]}
    />
    <p className="end">The core holds it to this list, and refuses any other write.</p>
  </>
);

function Settings({ plugin: { id, settings } }: { plugin: EnginePlugin }) {
  const service = useService('plugins');
  const act = useAct();
  if (!settings.length) return <p className="end">{id} has nothing to set.</p>;
  return settings.map(({ id: setting, name, about, options, value }) => (
    <div key={setting} className="pst">
      <h3>{name}</h3>
      <p>{about}</p>
      <Segmented
        label={name}
        options={options}
        value={value}
        onPick={(i) => act(() => service.set(id, setting, i), `${name}: ${options[i]}.`)}
      />
    </div>
  ));
}

/** The command for the next build, with a button that copies it. */
function Command({ crate }: { crate: string }) {
  const { say } = useStudio();
  const text = buildWith(crate);
  const copy = () =>
    navigator.clipboard.writeText(text).then(
      () => say('Copied.'),
      () => say("Your browser didn't let me copy it.", 'error'),
    );
  return (
    <div className="pcm">
      <Code label="The command">{text}</Code>
      <IconButton of="copy" label="Copy the command" tip="Copy" onClick={copy} />
    </div>
  );
}

/** Studio can't add one to a running server, so it says how. */
function Adding() {
  const [crate, setCrate] = useState('');
  return (
    <Detail
      name="Add a plugin"
      about="With the next build of your server."
      end={
        <Foot>
          <p>Adding one while the server runs comes with WASM plugins, after version 1.0.</p>
        </Foot>
      }
    >
      <div className="fix">
        <TextField
          id="plugin-crate"
          label="Name of the crate"
          placeholder="lotaki-watch"
          value={crate}
          onChange={(e) => setCrate(e.target.value.toLowerCase().replace(/[^a-z0-9_-]/g, ''))}
        />
        <Command crate={crate} />
      </div>
      <Steps>
        <Step color="#3f9ea5">Read what it does. It runs inside your server, so it can do whatever your own code can.</Step>
        <Step color="#3f9ea5">Run the command. It builds a server with everything you have now and this one.</Step>
        <Step color="#3f9ea5">Start that server. It checks that all plugins fit together before it opens your data.</Step>
        <Step color="#3f9ea5">Look at &ldquo;{VIEWS.may}&rdquo; here, and see what it said it needs.</Step>
      </Steps>
    </Detail>
  );
}
