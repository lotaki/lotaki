'use client';

import { Answer, IconButton, Rows, Title, useAct, useAsk, useService } from '@lotaki/studio/ui';

export default function Keys() {
  const keys = useAsk('keys', (s) => s.list());
  const service = useService('keys');
  const act = useAct();
  return (
    <>
      <Title name="Keys." lead="What can connect to this tenant, and what each one may do." />
      <Answer of={keys}>
        {(all) =>
          all.length ? (
            <Rows
              label="Keys"
              className="ids"
              head={['Key', 'Acts as', 'May', 'Last used']}
              rows={all.map(({ id, actsAs, may, lastUsed, revoked }) => {
                const word = revoked ? 'Undo' : 'Revoke';
                return {
                  key: id,
                  off: revoked,
                  cells: [id, actsAs, may, revoked ? 'Revoked' : lastUsed],
                  action: (
                    <IconButton
                      of={revoked ? 'undo' : 'revoke'}
                      label={`${word} ${id}`}
                      tip={word}
                      onClick={() =>
                        act(
                          () => service.setRevoked(id, !revoked),
                          revoked ? `${id} works again.` : `${id} is revoked.`,
                        )
                      }
                    />
                  ),
                };
              })}
            />
          ) : (
            <p className="emp">Nothing can connect yet.</p>
          )
        }
      </Answer>
    </>
  );
}
