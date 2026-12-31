import assert from "node:assert/strict";
import { existsSync, globSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { AGENTS, SITE, tellCommand, WAYS } from "../src/lib/site.ts";

/** What `pnpm build` made. */
const output = fileURLToPath(new URL("../dist/client/", import.meta.url));
const repository = fileURLToPath(new URL("../../../", import.meta.url));

const pages = new Map(
  globSync("**/*.html", { cwd: output }).map((file) => [
    `/${file.replaceAll("\\", "/").replace(/(^|\/)index\.html$/, "").replace(/\.html$/, "")}`,
    readFileSync(output + file, "utf8"),
  ]),
);

test("every page of the docs is a file with its own title", () => {
  const sources = globSync("docs/*.md", { cwd: repository });
  assert.ok(sources.length > 5);
  for (const source of sources) {
    const title = /^title: (.+)$/m.exec(readFileSync(repository + source, "utf8"))?.[1];
    const page = pages.get(`/${source.replaceAll("\\", "/").replace(/(\/index)?\.md$/, "")}`);
    assert.ok(page?.includes(`<title>${title} · Pocketop</title>`), source);
  }
});

test("links between the pages lead somewhere", () => {
  let count = 0;
  for (const [address, html] of pages) {
    for (const [, link] of html.matchAll(/<a [^>]*href="([^"]+)"/g)) {
      if (/^(https?|mailto):/.test(link!)) continue;
      const [path, anchor] = link!.split("#");
      const target = pages.get((path || address).replace(/(.)\/$/, "$1"));
      assert.ok(target, `${address}: ${link}`);
      if (anchor) assert.ok(target.includes(`id="${anchor}"`), `${address}: ${link}`);
      count++;
    }
  }
  assert.ok(count > 50);
});

test("search engines get one address for each page, and a list of them all", () => {
  const listed = [...readFileSync(`${output}sitemap.xml`, "utf8").matchAll(/<loc>(.+)<\/loc>/g)].map(([, url]) => url!);
  const shown = [...pages.keys()].filter((address) => address !== "/404").map((address) => SITE + address);
  assert.deepEqual(listed.sort(), shown.sort());
  assert.match(readFileSync(`${output}robots.txt`, "utf8"), new RegExp(`^Sitemap: ${SITE}/sitemap.xml$`, "m"));

  const titles = new Set();
  for (const [address, html] of pages) {
    const canonical = [...html.matchAll(/<link rel="canonical" href="([^"]+)"/g)].map(([, url]) => url);
    assert.deepEqual(canonical, address === "/404" ? [] : [SITE + address]);
    if (address === "/404") continue;
    const title = /<title>([^<]+)<\/title>/.exec(html)![1];
    assert.ok(html.includes(`<meta property="og:title" content="${title}"/>`), address);
    titles.add(title);
  }
  assert.equal(titles.size, listed.length);
  const [, facts] = /<script type="application\/ld\+json">(.+?)<\/script>/.exec(pages.get("/")!)!;
  assert.equal(JSON.parse(facts!)["@graph"][1].name, "Pocketop");
});

test("everything names the same website", () => {
  for (const file of ["README.md", "docs/install.md", "apps/web/public/install.sh", "apps/web/public/install.ps1"]) {
    const found = readFileSync(repository + file, "utf8").match(/https:\/\/[\w.-]+(?=\/install\.)/g);
    assert.deepEqual([...new Set(found)], [SITE], file);
  }
});

test("every page of the docs is a Markdown file that can be read alone", () => {
  const list = readFileSync(`${output}llms.txt`, "utf8");
  const all = readFileSync(`${output}llms-full.txt`, "utf8");
  for (const source of globSync("docs/*.md", { cwd: repository })) {
    const name = source.replaceAll("\\", "/").split("/").at(-1)!;
    const [, title, description] = /^---\ntitle: (.+)\ndescription: (.+)\n---/.exec(
      readFileSync(repository + source, "utf8"),
    )!;
    const text = readFileSync(`${output}docs/${name}`, "utf8");
    assert.ok(text.startsWith(`# ${title}\n\n> ${description}\n\n`), name);
    assert.ok(list.includes(`- [${title}](${SITE}/docs/${name}): ${description}\n`), name);
    assert.ok(all.includes(text), name);

    const prose = text.replace(/```[\s\S]*?```|`[^`\n]+`/g, "");
    const links = [...prose.matchAll(/\]\(([^)\s]+)|^\[[^\]]+\]: (\S+)|(?:href|src)="([^"]+)"/gm)];
    for (const [, ...link] of links) {
      const address = link.find(Boolean)!;
      assert.match(address, /^(https?|mailto):/, name);
      const page = address.startsWith(`${SITE}/docs/`) && address.slice(SITE.length + 1).split("#")[0]!;
      if (page) assert.ok(existsSync(output + page), `${name}: ${address}`);
      const picture = address.split("/main/docs/")[1];
      if (picture) assert.ok(existsSync(`${repository}docs/${picture}`), `${name}: ${address}`);
    }

    const page = pages.get(`/docs/${name}`.replace(/(\/index)?\.md$/, ""))!;
    assert.match(page, /<button[^>]*>(<svg.*?<\/svg>)?Copy Markdown/, name);
    assert.match(page, /<button[^>]*>Open in<svg/, name);
  }
});

test("the worker runs for /ingest only, so pages stay files", async () => {
  assert.deepEqual(JSON.parse(readFileSync(`${output}_routes.json`, "utf8")), {
    version: 1,
    include: ["/ingest/*"],
    exclude: [],
  });
  const { default: worker } = await import(`${output}_worker.js`);
  const response = await worker.fetch(new Request(`${SITE}/ingest/region`, { headers: { "cf-ipcountry": "US" } }), {});
  assert.deepEqual(await response.json(), { country: "US", asks: false });
});

test("only our own scripts run, not the analytics that Cloudflare puts into the pages", () => {
  assert.match(readFileSync(`${output}_headers`, "utf8"), /^\/\*\n  Content-Security-Policy: script-src 'self' 'unsafe-inline' blob:$/m);
  for (const [address, html] of pages) assert.doesNotMatch(html, /<script[^>]+src="(?!\/)/, address);
});

test("the privacy page says all that collected.json says, and promises no anonymity", () => {
  const page = pages.get("/privacy")!.replaceAll("<!-- -->", "").replaceAll("&#x27;", "'").replaceAll("&quot;", '"');
  const { why, safe, never, collected } = JSON.parse(
    readFileSync(`${repository}packages/telemetry/collected.json`, "utf8"),
  );
  for (const text of [why, safe, ...never, ...collected.flatMap((entry: any) => [entry.label, entry.text])]) {
    assert.ok(page.includes(text), text);
  }
  assert.doesNotMatch(page, /anonym/i);
});

test("the documentation has the commands of the download page", () => {
  const text = readFileSync(`${repository}docs/install.md`, "utf8");
  for (const { id, install } of WAYS) assert.ok(text.includes(install), `docs/install.md differs for ${id}`);
});

test("AI agents get the text and the commands that the documentation shows", () => {
  const page = readFileSync(`${repository}docs/ai-agents.md`, "utf8");
  const [, text] = /```markdown\n([\s\S]*?)```\n/.exec(page)!;
  // The empty line keeps it apart from what is in the file already.
  assert.equal(readFileSync(`${output}agents.md`, "utf8"), `\n${text}`);
  for (const agent of AGENTS) assert.ok(page.includes(tellCommand(agent, "sh")), agent.id);
  assert.ok(page.includes(tellCommand(AGENTS[0], "powershell")));
});
