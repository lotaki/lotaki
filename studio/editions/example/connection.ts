import { exampleConnection } from '@lotaki/studio/connections/example';

const notes = new Map<string, string>();

// here you look after your tenants and not the server, so Settings has no part for that
export default exampleConnection({
  note: ({ tenant, changed }) => ({
    read: async () => notes.get(tenant) ?? '',
    async save(note) {
      notes.set(tenant, note);
      changed();
    },
  }),
}, { operator: false });
