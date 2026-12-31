/** ?fail=session,tenants in the address chooses what goes wrong. */
export const fails = (what: string) =>
  (new URLSearchParams(location.search).get('fail') ?? '').split(',').includes(what);
