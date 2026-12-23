import assert from "node:assert/strict";
import { globSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { SITE } from "../src/lib/site.ts";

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
      if (/^https?:/.test(link!)) continue;
      const [path, anchor] = link!.split("#");
      const target = pages.get((path || address).replace(/(.)\/$/, "$1"));
      assert.ok(target, `${address}: ${link}`);
      if (anchor) assert.ok(target.includes(`id="${anchor}"`), `${address}: ${link}`);
      count++;
    }
  }
  assert.ok(count > 50);
});

test("everything names the same website", () => {
  for (const file of ["README.md", "docs/install.md", "apps/web/public/install.sh", "apps/web/public/install.ps1"]) {
    const found = readFileSync(repository + file, "utf8").match(/https:\/\/[\w.-]+(?=\/install\.)/g);
    assert.deepEqual([...new Set(found)], [SITE], file);
  }
  const { hostname } = new URL(SITE);
  assert.ok(readFileSync(repository + "apps/web/wrangler.jsonc", "utf8").includes(`"${hostname}"`));
});
