'use client';

import {
  Answer,
  cleaned,
  Confirm,
  Detail,
  Foot,
  IconButton,
  IconGo,
  Nothing,
  Part,
  plural,
  Sign,
  Split,
  Table,
  TextField,
  Title,
  useAsk,
  useGoTo,
  useOnce,
  useRest,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import { useState } from 'react';
import './auth.css';
import { NEW, type OtherService } from './share';
import { NothingElse } from './ways';

/** The address goes on with the id of a service, or with "new". */
export default function ConnectionsPage() {
  const services = useAsk('auth', (s) => s.services());
  const { may } = useStudio();
  return (
    <>
      <Title name="Connections.">
        {may(OPERATOR) && (
          <IconGo of="add" label="Connect a service" className="btn go" page="signing-in/connections" rest={[NEW]} />
        )}
      </Title>
      <Answer of={services} shape="list">{(all) => <Lists all={all} />}</Answer>
    </>
  );
}

function Lists({ all }: { all: OtherService[] }) {
  const [id] = useRest();
  const goTo = useGoTo();
  const { may } = useStudio();
  const one = all.find((s) => s.id === id);
  const right = () => {
    if (one || (id === NEW && may(OPERATOR))) return <OneService key={id} service={one} />;
    return (
      <Nothing of="edge" title={id && id !== NEW ? `There's no service called ${id}` : 'No service is open'}>
        Pick one, and you see what it&apos;s set up with and which facts about somebody your schema takes from it.
      </Nothing>
    );
  };
  return (
    <Split
      label="Services"
      back="Every service"
      none="Nobody signs in through another service."
      options={all.map((s) => ({
        name: s.name,
        about: s.address,
        note: s.on ? plural(s.used, 'account') : 'Off',
        tone: 'mu',
      }))}
      value={all.findIndex((s) => s.id === id)}
      onPick={(i) => goTo('signing-in/connections', [all[i].id], { replace: !!id })}
    >
      {right()}
    </Split>
  );
}

function OneService({ service: now }: { service?: OtherService }) {
  const service = useService('auth');
  const { may } = useStudio();
  const act = useOnce();
  const goTo = useGoTo();
  const [name, setName] = useState(now?.name ?? '');
  const [address, setAddress] = useState(now?.address ?? '');
  const [client, setClient] = useState(now?.client ?? '');
  const [secret, setSecret] = useState('');
  const operator = may(OPERATOR);
  const isSame = !!now && name === now.name && address === now.address && client === now.client && !secret;
  const isFull = [cleaned(name, 40), address.trim(), client.trim(), now ? 'kept' : secret].every(Boolean);
  const set = (one: OtherService) =>
    act(
      () => service.setService(one.id, !one.on),
      one.on ? `Nobody can sign in through ${one.name} now.` : `${one.name} is on the sign-in page again.`,
    );
  const save = async () => {
    let id = '';
    const words = now ? `${name} is saved.` : `${name} is connected. Its button is on the sign-in page.`;
    if (!(await act(async () => void (id = await service.saveService({ id: now?.id, name: name.trim(), address: address.trim(), client: client.trim(), secret })), words)))
      return;
    setSecret('');
    if (!now) goTo('signing-in/connections', [id], { replace: true });
  };
  return (
    <Detail
      name={now?.name ?? 'Connect a service'}
      about={now ? now.address : 'Any service that speaks OpenID Connect.'}
      end={
        <Foot
          actions={
            operator && (
              <>
                {now && now.on && !!now.only && (
                  <Confirm
                    label={`Turn off ${now.name}`}
                    summary={<Sign of="kill" />}
                    title={`Turn off ${now.name}?`}
                    yes={{ name: 'Turn it off', className: 'no', do: () => set(now) }}
                  >
                    <NothingElse only={now.only} />
                  </Confirm>
                )}
                {now && !(now.on && now.only) && (
                  <IconButton
                    of={now.on ? 'kill' : 'again'}
                    className="btn"
                    label={now.on ? `Turn off ${now.name}` : `Turn on ${now.name}`}
                    onClick={() => set(now)}
                  />
                )}
                <button className="btn go" type="submit" form="service" disabled={isSame || !isFull}>
                  Save
                </button>
              </>
            )
          }
        >
          <p>{operator ? 'It counts for every tenant on this server.' : `Changing it takes the right called ${OPERATOR}.`}</p>
        </Foot>
      }
    >
      <form
        id="service"
        className="frm"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        <TextField id="s-name" label="Name on its button" value={name} disabled={!operator} onChange={(e) => setName(e.target.value)} />
        <TextField id="s-address" label="Address" type="url" value={address} disabled={!operator} onChange={(e) => setAddress(e.target.value)} />
        <TextField id="s-client" label="Client ID" value={client} disabled={!operator} onChange={(e) => setClient(e.target.value)} />
        <TextField
          id="s-secret"
          label="Secret"
          type="password"
          placeholder={now && 'There is one, and nobody can read it back'}
          value={secret}
          disabled={!operator}
          onChange={(e) => setSecret(e.target.value)}
        />
      </form>
      {now && (
        <section>
          <Part name="What it says about somebody" note="It ends with their session" />
          {now.facts.length ? (
            <div className="fg">
              <Table
                className="ids"
                head={['Fact', 'What it is', 'In your schema']}
                rows={now.facts.map((f) => ({
                  key: f.name,
                  cells: [f.name, f.about, f.trusted ? 'Trusted' : <span key="t" className="mu">Not named, so no rule can use it</span>],
                }))}
              />
            </div>
          ) : (
            <p className="mu">Only who they are.</p>
          )}
        </section>
      )}
    </Detail>
  );
}
