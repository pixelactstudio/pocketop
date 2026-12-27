import assert from "node:assert/strict";
import { existsSync, globSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { FACE_ARCHIVE, FILES } from "../src/lib/site.ts";

const repository = fileURLToPath(new URL("../../../", import.meta.url));
const page = readFileSync(new URL("../dist/client/faces/index.html", import.meta.url), "utf8")
  .replaceAll("<!-- -->", "")
  .replaceAll("&quot;", '"')
  .replaceAll("&#x27;", "'")
  .replaceAll("&gt;", ">")
  .replaceAll("&lt;", "<")
  .replaceAll("&amp;", "&");
const guide = readFileSync(`${repository}docs/faces.md`, "utf8");

test("every ready-made face is on the page, with its sentence and both pictures", () => {
  const manifests = globSync("apps/faces/*/face.toml", { cwd: repository });
  assert.equal(manifests.length, 10, "the texts of the website say ten");
  for (const file of manifests) {
    const name = file.replaceAll("\\", "/").split("/").at(-2)!;
    const text = /^description = "(.+)"$/m.exec(readFileSync(repository + file, "utf8"))![1]!;
    assert.ok(page.includes(`<section id="${name}"`), name);
    assert.ok(page.includes(`${text}.</p>`), name);
    for (const command of ["face install", "--face", "face use"]) {
      assert.ok(page.includes(`pocketop ${command} ${name}<`), `${command} ${name}`);
    }
    assert.match(page, new RegExp(`<img[^>]*src="/assets/${name}-[^"]+\\.png"`));
    assert.ok(existsSync(`${repository}docs/images/faces/${name}-history.png`), name);
  }
});

test("the code is that of the guide", () => {
  const code = /```python\n([\s\S]+?)\n```/.exec(guide)![1]!;
  assert.ok(page.includes(code));
});

test("the archives are those that a release makes", () => {
  const build = readFileSync(`${repository}.github/workflows/build.yml`, "utf8");
  const job = build.slice(build.indexOf("\n  faces:"), build.indexOf("\n  android:"));
  const targets = [...job.matchAll(/target: ([\w-]+),/g)].map(([, target]) => target!);
  const names = FILES.find(({ system }) => system === "Faces")!.files.map(({ name }) => name);
  assert.deepEqual(
    names.toSorted(),
    targets.map((target) => `pocketop-faces-${target}.${target.includes("windows") ? "zip" : "tar.gz"}`).toSorted(),
  );
  const pack = readFileSync(`${repository}packaging/faces.sh`, "utf8");
  assert.ok(pack.includes('pack "pocketop-face-$name"') && pack.includes("pack pocketop-faces "));
  assert.ok(FACE_ARCHIVE.startsWith("pocketop-face-panels-") && targets.some((target) => FACE_ARCHIVE.includes(target)));
});
