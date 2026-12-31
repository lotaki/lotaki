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
    ? 'let db = lotaki::connect("lotaki://localhost").await?;'
    : 'let db = lotaki::open("./data").await?;';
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
        lang="rust"
        text={`${open}\nlet acme = db.tenant("acme")\n    .as_person(jo.id);`}
      />
      <div className="tied">
        {server ? (
          <>
            <div>
              <Chip icon="rust" name="Rust" />
              <Chip icon="typescript" name="TypeScript" />
              <Chip icon="braces" name="Python" />
              <Chip icon="square-function" name="Go" />
              <Chip icon="react" name="React" />
              <Chip icon="modelcontextprotocol" name="MCP" />
            </div>
            <div>
              <Chip icon="server" name="Server" />
              <span className="lo">Lotaki</span>
            </div>
            <p>
              Tenant identity comes directly from the authenticated session, so no client can cross
              tenant boundaries.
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
            <p>Zero network hops for reads and no external daemon to manage.</p>
          </>
        )}
      </div>
    </div>
  );
}
