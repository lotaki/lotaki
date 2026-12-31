/** For tests/all.mjs: builds that keep the code as written, so what ran can be traced back to it. */
const readable = {
  distDir: process.env.SITE_BUILD,
  productionBrowserSourceMaps: true,
  experimental: {
    serverSourceMaps: true,
    turbopackMinify: false,
    turbopackScopeHoisting: false,
    turbopackRemoveUnusedImports: false,
    turbopackRemoveUnusedExports: false,
  },
};

/** @type {import('next').NextConfig} */
export default {
  reactStrictMode: true,
  // for reading files, because you can start the site from any folder
  env: { SITE_FOLDER: import.meta.dirname },
  ...(process.env.SITE_BUILD && readable),
  // each page reads all documents first, and a busy computer needs more than a minute for that
  staticPageGenerationTimeout: 300,
  // otherwise Next.js looks for the project in the folders above
  turbopack: { root: import.meta.dirname },
  async rewrites() {
    return [
      {
        source: '/docs/:path*.md',
        destination: '/llms.mdx/docs/:path*.md',
      },
      {
        source: '/docs/:path*.txt',
        destination: '/llms.mdx/docs/:path*.txt',
      },
    ];
  },
};
