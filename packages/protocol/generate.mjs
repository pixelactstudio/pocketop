// Writes src/ from the Rust types. With --check, fails when that changes something.
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const src = new URL("src/", import.meta.url);
const read = () =>
  new Map(
    readdirSync(src)
      .sort()
      .map((name) => [name, readFileSync(new URL(name, src), "utf8")]),
  );

const before = read();
for (const name of before.keys()) rmSync(new URL(name, src));
try {
  execFileSync("cargo", ["test", "-q", "-p", "pocketop-core", "--lib", "--features", "ts", "export_bindings"], {
    cwd: new URL("../../apps/agent/", import.meta.url),
    stdio: ["ignore", "ignore", "inherit"],
  });
} catch (error) {
  // The Rust code does not compile. That is no reason to lose the types.
  for (const [name, text] of before) writeFileSync(new URL(name, src), text);
  throw error;
}
const index = [...read().keys()]
  .map((name) => `export type * from "./${name.replace(/\.ts$/, "")}";\n`)
  .join("");
writeFileSync(new URL("index.ts", src), index);

if (process.argv.includes("--check")) {
  const after = read();
  const changed = [...new Set([...before.keys(), ...after.keys()])].filter(
    (name) => before.get(name) !== after.get(name),
  );
  if (changed.length > 0) {
    console.error(`packages/protocol is out of date: ${changed.join(", ")}`);
    process.exit(1);
  }
}
