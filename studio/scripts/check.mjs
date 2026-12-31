/** node scripts/check.mjs standard example. Says whether those editions fit together, without a build. */
import { readEdition } from './read-edition.mjs';

for (const name of process.argv.slice(2))
  try {
    const { plugins } = await readEdition(name);
    console.log(`${name}: fine, with ${plugins.map((p) => p.id).join(', ')}`);
  } catch (e) {
    console.error(e.cause ?? e.message);
    if (e.cause) console.error(e.message);
    process.exitCode = 1;
  }
