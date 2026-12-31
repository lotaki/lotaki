import type { Table } from '@lotaki/studio/plugins/tables/share';
import type { ComponentProps } from 'react';
import { CodeText } from './pieces';
import { suggest, type Mistake } from './share';

/** The text of a query. */
export const QueryText = ({
  tables,
  mistake,
  ...rest
}: { tables: Table[]; mistake?: Mistake } & Pick<
  ComponentProps<typeof CodeText>,
  'text' | 'onChange' | 'onCaret'
>) => (
  <CodeText
    label="The query"
    language="dql"
    suggest={(text, at) => suggest(text, at, tables)}
    goesOn
    mistake={mistake && { ...mistake, better: /^Did you mean "(.+)"\?$/.exec(mistake.hint ?? '')?.[1] }}
    {...rest}
  />
);
