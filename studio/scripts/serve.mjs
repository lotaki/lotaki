/*
 * Hands out a finished build, the way the engine's binary would. The rules: files as they are, index.html
 * for a folder, and 404.html with the status 404 for everything else.
 *
 *   node scripts/serve.mjs example 3438
 *
 * The tests give it port 0, for any port that's free, and another folder than out/ as a third word.
 */
import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import path from 'node:path';
import { folderOf, ROOT } from './read-edition.mjs';

const [edition = 'standard', port = '3418', folder = 'out'] = process.argv.slice(2);
const root = path.join(ROOT, folder, folderOf(edition));
if (!existsSync(path.join(root, 'index.html'))) {
  console.error(`There's no build of ${edition}. Run: STUDIO_EDITION=${edition} pnpm build`);
  process.exit(1);
}
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.json': 'application/json',
  '.woff2': 'font/woff2',
};
const isFile = (file) => existsSync(file) && statSync(file).isFile();

const server = createServer((request, response) => {
  let asked = '/';
  try {
    asked = decodeURIComponent(new URL(request.url, 'http://studio').pathname);
  } catch {
    // an address that can't be read is one we don't have
    asked = '/404.html';
  }
  let file = path.join(root, asked);
  if (existsSync(file) && statSync(file).isDirectory()) file = path.join(file, 'index.html');
  // the browser cleans up "..", and someone who writes their own requests doesn't
  const found = file.startsWith(root + path.sep) && isFile(file) && asked !== '/404.html';
  if (!found) file = path.join(root, '404.html');
  response.writeHead(found ? 200 : 404, {
    'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream',
    // names under _next/static change with their contents
    'cache-control': asked.startsWith('/_next/static/')
      ? 'public, max-age=31536000, immutable'
      : 'no-cache',
    'x-content-type-options': 'nosniff',
  });
  createReadStream(file).pipe(response);
});
server.listen(+port, '127.0.0.1', () =>
  console.log(`${edition} at http://localhost:${server.address().port}`),
);
