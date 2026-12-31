'use client';

import { useState } from 'react';
import { Icon, type IconName } from '../icon';
import { Code, Segmented } from '../ui';

const Chip = ({ icon, name }: { icon: IconName; name: string }) => (
  <span>
    <Icon name={icon} />
    {name}
  </span>
);

/** The same engine inside your program or on a server. */
export function WhereItRuns() {
  const [server, setServer] = useState(0);
  const open = server
    ? 'let db = lotaki::<b>connect</b>("lotaki://localhost").await?;'
    : 'let db = lotaki::<b>open</b>("./data").await?;';
  return (
    <div className="win">
      <Segmented
        className="flat"
        label="Where it runs"
        options={['In your process', 'On a server']}
        value={server}
        onPick={setServer}
      />
      <Code
        label="Opening the database in Rust"
        text={`${open}\nlet acme = db.tenant("acme")\n    .as_person(jo.id);`}
      />
      <div className="tied">
        {server ? (
          <>
            <div>
              <Chip icon="rust" name="Rust" />
              <Chip icon="typescript" name="TypeScript" />
              <Chip icon="react" name="React" />
              <Chip icon="modelcontextprotocol" name="Any MCP client" />
            </div>
            <div>
              <Chip icon="server" name="Server" />
              <span className="lo">Lotaki</span>
            </div>
            <p>
              The tenant comes from the login here, so a client can&apos;t pick somebody
              else&apos;s.
            </p>
          </>
        ) : (
          <>
            <div>
              <Chip icon="rust" name="Your Rust app" />
              <span className="lo">Lotaki</span>
            </div>
            <div>
              <Chip icon="file-text" name="A folder, ./data" />
            </div>
            <p>Reads don&apos;t cross a network, and there&apos;s nothing else to start.</p>
          </>
        )}
      </div>
    </div>
  );
}
