import assert from "node:assert/strict";
import { existsSync, globSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { FILES, FRONTENDS_ARCHIVE, frontendsCommand } from "../src/lib/site.ts";

const repository = fileURLToPath(new URL("../../../", import.meta.url));
const page = readFileSync(new URL("../dist/client/frontends/index.html", import.meta.url), "utf8")
  .replaceAll("<!-- -->", "")
  .replaceAll("&quot;", '"')
  .replaceAll("&#x27;", "'")
  .replaceAll("&gt;", ">")
  .replaceAll("&lt;", "<")
  .replaceAll("&amp;", "&");
const guide = readFileSync(`${repository}docs/frontends.md`, "utf8");

test("every ready-made frontend is on the page, with its sentence and both pictures", () => {
  const manifests = globSync("apps/frontends/*/frontend.toml", { cwd: repository });
  assert.equal(manifests.length, 10, "the texts of the website say ten");
  for (const file of manifests) {
    const name = file.replaceAll("\\", "/").split("/").at(-2)!;
    const text = /^description = "(.+)"$/m.exec(readFileSync(repository + file, "utf8"))![1]!;
    assert.ok(page.includes(`<section id="${name}"`), name);
    assert.ok(page.includes(`${text}.</p>`), name);
    assert.ok(page.includes(`frontend = "${name}"`), name);
    assert.match(page, new RegExp(`<img[^>]*src="/assets/${name}-[^"]+\\.png"`));
    assert.ok(existsSync(`${repository}docs/images/frontends/${name}-history.png`), name);
  }
});

test("commands and code are those of the guide", () => {
  for (const system of ["linux", "macos", "windows"] as const) {
    assert.ok(guide.includes(frontendsCommand(system)), system);
    assert.match(frontendsCommand(system, "nightly"), /releases\/download\/nightly\//);
  }
  const code = /```python\n([\s\S]+?)\n```/.exec(guide)![1]!;
  assert.ok(page.includes(code));
});

test("the archives are those that a release makes", () => {
  const build = readFileSync(`${repository}.github/workflows/build.yml`, "utf8");
  const job = build.slice(build.indexOf("\n  frontends:"), build.indexOf("\n  android:"));
  const targets = [...job.matchAll(/target: ([\w-]+),/g)].map(([, target]) => target!);
  const names = FILES.find(({ system }) => system === "Frontends")!.files.map(({ name }) => name);
  assert.deepEqual(
    names.toSorted(),
    targets.map((target) => `pocketop-frontends-${target}.${target.includes("windows") ? "zip" : "tar.gz"}`).toSorted(),
  );
  assert.ok(names.includes(FRONTENDS_ARCHIVE));
});
