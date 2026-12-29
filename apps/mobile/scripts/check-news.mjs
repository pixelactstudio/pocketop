// Stops a pull request that gives the app something new and does not say so in "What is new". Runs in
// .github/workflows/pr-title.yml, with the title, the text and the changed files of the pull request.
import { readFileSync } from 'node:fs';
import { env } from 'node:process';

import { NEWS } from '../src/lib/news.ts';

const FILE = 'apps/mobile/src/lib/news.ts';

/** What is missing, or null. `after` is that of the newest entry, `version` the one of the app. */
export function missing({ title, body, files, after, version }) {
  const changesApp = files.some((file) => /^apps\/mobile\/(src|modules)\//.test(file) && !/\.test\.ts$|\/test\//.test(file));
  if (!/^feat(\([^)]*\))?!?:/.test(title) || !changesApp) return null;
  // The template explains it in a comment, which is no reason.
  if (/^No news: *\S/m.test(body.replace(/<!--[\s\S]*?-->/g, ''))) return null;
  if (!files.includes(FILE)) {
    return `This changes the app, but not ${FILE}. Add what people can do now, or write "No news: " and the reason into the text of the pull request.`;
  }
  if (after !== version) {
    return `The newest entry of ${FILE} is from after ${after}, and ${version} is out. Begin a new entry with after: '${version}', and delete the pictures of the old one.`;
  }
  return null;
}

if (import.meta.main) {
  const { expo } = JSON.parse(readFileSync(new URL('../app.json', import.meta.url), 'utf8'));
  const says = missing({
    title: env.TITLE ?? '',
    body: env.BODY ?? '',
    files: (env.FILES ?? '').split('\n'),
    after: NEWS[0].after,
    version: expo.version,
  });
  if (says) {
    console.error(says);
    process.exit(1);
  }
}
