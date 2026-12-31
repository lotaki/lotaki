'use client';

import { Toggle, useStudio } from '@lotaki/studio/ui';

export default function Plugins() {
  const { plugins, turn, say } = useStudio();
  return (
    <>
      {plugins.map(({ plugin: { id, name, about, required }, off }) => (
        <Toggle
          key={id}
          name={name}
          note={off ? `${about} ${off}` : about}
          checked={!off}
          disabled={required}
          onChange={(on) => {
            turn(id, on);
            say(`${name} is ${on ? 'on' : 'off'}.`);
          }}
        />
      ))}
      <p className="nt mu">
        This is kept in your browser and changes nothing for anybody else. What you may read or do is
        up to the server, whether a page is on or off.
      </p>
    </>
  );
}
