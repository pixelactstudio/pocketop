// Fills the version and the checksums of a release into the manifests of the package managers.
//
//   node packaging/manifests.mjs <version> <SHA256SUMS> <output directory>

import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const [version, sums, output] = process.argv.slice(2);
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version ?? "") || !sums || !output) {
  console.error("Usage: manifests.mjs <version> <SHA256SUMS> <output directory>");
  process.exit(2);
}
const hashes = new Map(
  readFileSync(sums, "utf8")
    .trim()
    .split("\n")
    .map((line) => line.split(/\s+\*?/).reverse()),
);
const here = dirname(fileURLToPath(import.meta.url));
mkdirSync(output, { recursive: true });
let failed = false;
for (const file of ["homebrew/pocketop.rb", "scoop/pocketop.json", "aur/PKGBUILD"]) {
  const missing = [];
  const text = readFileSync(join(here, file), "utf8")
    .replaceAll("@VERSION@", version)
    .replace(/@SHA256:(.+?)@/g, (_, target) => {
      const hash = hashes.get(`pocketop-${version}-${target}`);
      if (!/^[0-9a-f]{64}$/.test(hash ?? "")) missing.push(target);
      return hash;
    });
  if (missing.length > 0) {
    // macOS builds may fail without stopping a release. Then only Homebrew has to wait.
    console.error(`${file} left out: no checksum for ${missing.join(", ")}`);
    failed ||= missing.some((target) => !target.includes("apple"));
    continue;
  }
  writeFileSync(join(output, basename(file)), text);
}
cpSync(join(here, "aur/pocketop.install"), join(output, "pocketop.install"));
if (failed) process.exit(1);
