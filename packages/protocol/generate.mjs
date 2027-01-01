// Writes src/ from the Rust types, and all of them together for `pocketop face new` and
// docs/api.md. With --check, changes nothing and fails when that would change something.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const src = fileURLToPath(new URL("src/", import.meta.url));
const read = (folder) =>
  new Map(
    readdirSync(folder)
      .sort()
      .map((name) => [name, readFileSync(join(folder, name), "utf8")]),
  );

const before = read(src);
// Not in src/, which `pnpm lint` reads at the same time.
const made = mkdtempSync(join(tmpdir(), "pocketop-types-"));
let after;
try {
  execFileSync("cargo", ["test", "-q", "-p", "pocketop-core", "--lib", "--features", "ts", "export_bindings"], {
    cwd: new URL("../../apps/agent/", import.meta.url),
    env: { ...process.env, TS_RS_EXPORT_DIR: made },
    stdio: ["ignore", "ignore", "inherit"],
  });
  after = read(made);
} finally {
  rmSync(made, { recursive: true });
}
const index = [...after.keys()]
  .map((name) => `export type * from "./${name.replace(/\.ts$/, "")}";\n`)
  .join("");

// One member per line, because people read this one. ts-rs only writes objects, lists, unions, texts
// and comments, so this is enough.
function format(type) {
  const tokens = type.match(/\/\*\*[^]*?\*\/|"[^"]*"|[{}<>,;|]|\[[^\]]*\]|[^\s{}<>,;|"[\]]+/g);
  let at = 0;
  const comment = (text, indent) => {
    const lines = text.split("\n").map((line) => line.replace(/^\s*(\/\*\*|\*\/|\*)\s?/, "").trimEnd());
    const words = lines.filter(Boolean);
    if (words.length === 1) return `${indent}/** ${words[0]} */\n`;
    return `${indent}/**\n${words.map((line) => `${indent} * ${line}\n`).join("")}${indent} */\n`;
  };
  const value = (indent) => {
    let text = "";
    while (at < tokens.length && !/^[,;}]$/.test(tokens[at])) {
      const token = tokens[at++];
      const space = /[\w:=]$/.test(text) && !/^[<>]$/.test(token) ? " " : "";
      if (token === "{") text += space + members(indent);
      else if (token === "|") text += " | ";
      else text += space + token;
    }
    return text;
  };
  const members = (indent) => {
    const inner = `${indent}  `;
    const all = [];
    while (tokens[at] !== "}") {
      const about = tokens[at].startsWith("/**") ? comment(tokens[at++], inner) : "";
      all.push([about, value(inner).replace(/^"(\w+)":/, "$1:")]);
      if (tokens[at] === ",") at++;
    }
    at++;
    const short = `{ ${all.map(([, member]) => member).join("; ")} }`;
    if (all.every(([about]) => !about) && short.length < 80) return short;
    return `{\n${all.map(([about, member]) => `${about}${inner}${member};\n`).join("")}${indent}}`;
  };
  const about = tokens[at].startsWith("/**") ? comment(tokens[at++], "") : "";
  // Lists of choices, such as all requests, have one per line.
  const isChoice = /\} \| \{/.test(type);
  const text = value(isChoice ? "    " : "");
  const isLong = isChoice || (text.length > 100 && !text.includes("{"));
  const lines = isLong ? text.replace(/ \| (?=[{"])/g, "\n  | ").replace("= ", "=\n  | ") : text;
  return `${about}${lines};`;
}

const types = [...after]
  .map(([, text]) => format(text.replace(/^(\/\/|import ).*\n/gm, "").trim()))
  .join("\n\n");
const starter = new URL("../../apps/agent/crates/cli/starter/protocol.d.ts", import.meta.url);
const docs = new URL("../../docs/api.md", import.meta.url);
const heading = "\n## All types\n";
const copies = [
  [
    starter,
    () => `// Everything that \`pocketop api\` takes and gives. You send \`Call\` and get \`Message\`.
// Made from the source of Pocketop. \`pocketop face new\` writes the one of your version.

${types}
`,
  ],
  [docs, (text) => `${text.split(heading)[0]}${heading}\n\`\`\`ts\n${types}\n\`\`\`\n`],
].map(([file, make]) => {
  const old = readFileSync(file, "utf8");
  return [file, old, make(old)];
});
after.set("index.ts", index);

if (process.argv.includes("--check")) {
  const changed = [...new Set([...before.keys(), ...after.keys()])].filter(
    (name) => before.get(name) !== after.get(name),
  );
  changed.push(...copies.filter(([, old, text]) => old !== text).map(([file]) => file.pathname.split("/").at(-1)));
  if (changed.length > 0) {
    console.error(`out of date: ${changed.join(", ")}`);
    process.exit(1);
  }
} else {
  for (const name of before.keys()) if (!after.has(name)) rmSync(join(src, name));
  for (const [name, text] of after) writeFileSync(join(src, name), text);
  for (const [file, , text] of copies) writeFileSync(file, text);
}
