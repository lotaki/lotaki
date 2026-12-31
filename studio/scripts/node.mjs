/**
 * Stops with a sentence when this Node can't run Studio. The versions are the ones under "engines" in
 * package.json. Next.js 16.5 starts on Node 27 and then answers every page with an error, so without this
 * you'd have to find out why yourself.
 */
export function checkNode(version = process.versions.node) {
  const [major, minor] = version.split('.').map(Number);
  if (major === 22 ? minor >= 18 : major === 23 ? minor >= 6 : major > 23 && major < 27) return;
  throw new Error(
    `Studio doesn't run on Node ${version}. Use Node 22, from 22.18 on. With fnm that's: fnm use 22`,
  );
}
