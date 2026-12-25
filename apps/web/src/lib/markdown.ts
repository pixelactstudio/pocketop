import { flattenTree } from "fumadocs-core/page-tree";
import { GITHUB, REPOSITORY, SITE } from "#/lib/site";
import { source } from "#/lib/source";

type Page = NonNullable<ReturnType<typeof source.getPage>>;

/** All pages of the docs, in the order of the sidebar. */
export const pages = () =>
  flattenTree(source.getPageTree().children).flatMap((item) => source.getNodePage(item) ?? []);

/** Where the Markdown of a page is. For a reader who has only this file, so with the whole address. */
const addressOf = (page: Page) => `${SITE}/docs/${page.path}`;

/** Code comes first in this pattern, so that nothing in it counts as a link. */
const LINK = /```[\s\S]*?```|`[^`\n]+`|(\]\()([^)\s]+)/g;

function absolute(link: string, page: Page) {
  if (/^\w+:/.test(link)) return link;
  if (/\.(png|svg|jpe?g|gif|webp)$/.test(link)) {
    return new URL(link, `https://raw.githubusercontent.com/${REPOSITORY}/main/docs/${page.path}`).href;
  }
  // To the Markdown of other pages, and to GitHub for all that is not in the docs.
  const target = new URL(link, addressOf(page)).href;
  return target.startsWith(`${SITE}/docs/`) ? target : target.replace(SITE, `${GITHUB}/blob/main`);
}

/** The page as one file that can be read without the website. */
export async function markdown(page: Page) {
  const text = (await page.data.getText("raw")).replace(/^---\n[\s\S]*?\n---\n/, "");
  const body = text.replace(LINK, (all, start?: string, link?: string) =>
    link ? start + absolute(link, page) : all,
  );
  return `# ${page.data.title}\n\n> ${page.data.description}\n\n${body.trim()}\n`;
}

const HEAD = `# Pocketop

> A tiny system monitor for Linux and Windows, with a year of history, alerts, an Android app, and a
> terminal interface that can be replaced by any program, called a frontend.
`;

export const llms = () =>
  `${HEAD}
All pages in one file: ${SITE}/llms-full.txt

## Docs

${pages()
  .map((page) => `- [${page.data.title}](${addressOf(page)}): ${page.data.description}`)
  .join("\n")}
`;

export async function llmsFull() {
  const texts = await Promise.all(
    pages().map(async (page) => `Source: ${addressOf(page)}\n\n${await markdown(page)}`),
  );
  return [HEAD, ...texts].join("\n---\n\n");
}

export const asText = (text: string) =>
  new Response(text, { headers: { "Content-Type": "text/plain; charset=utf-8" } });
