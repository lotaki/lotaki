import { defineEdition } from '@lotaki/studio';
import agents from '@lotaki/studio/plugins/agents';
import approvals from '@lotaki/studio/plugins/approvals';
import auth from '@lotaki/studio/plugins/auth';
import backups from '@lotaki/studio/plugins/backups';
import branches from '@lotaki/studio/plugins/branches';
import functions from '@lotaki/studio/plugins/functions';
import jobs from '@lotaki/studio/plugins/jobs';
import keys from '@lotaki/studio/plugins/keys';
import people from '@lotaki/studio/plugins/people';
import plugins from '@lotaki/studio/plugins/plugins';
import queries from '@lotaki/studio/plugins/queries';
import runs from '@lotaki/studio/plugins/runs';
import schema from '@lotaki/studio/plugins/schema';
import settings from '@lotaki/studio/plugins/settings';
import tables from '@lotaki/studio/plugins/tables';

export default defineEdition({
  id: 'standard',
  brand: {
    name: 'Lotaki Studio',
    mark: [
      ['#2a93a3', 'M3 3h11.5v8A10.5 10.5 0 0 0 25 21.5h8V33H13A10 10 0 0 1 3 23z'],
      ['#f3b65f', 'M17 3h7.5v3A5.5 5.5 0 0 0 30 11.5h3V19h-8a8 8 0 0 1-8-8z'],
      ['#e2543f', 'M27 3h6v6h-3a3 3 0 0 1-3-3z'],
    ],
  },
  home: 'tables',
  plugins: [
    agents,
    approvals,
    runs,
    tables,
    queries,
    functions,
    schema,
    branches,
    people,
    keys,
    auth,
    jobs,
    plugins,
    backups,
    settings,
  ],
  connection: () => import('@lotaki/studio/connections/example'),
});
