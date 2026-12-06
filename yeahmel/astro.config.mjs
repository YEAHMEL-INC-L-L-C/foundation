// yeahmel.com: a static site. Pages are built to dist/ and served by nginx on
// Cloud Run (see Dockerfile and nginx.conf).
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://www.yeahmel.com',
  trailingSlash: 'ignore',
  build: { format: 'directory' },
});
