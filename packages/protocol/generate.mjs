// Writes src/ from the Rust types, and all of them together for `pocketop frontend new` and
// docs/api.md. With --check, fails when that changes something.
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

const types = [...read()]
  .filter(([name]) => name !== "index.ts")
  .map(([, text]) => format(text.replace(/^(\/\/|import ).*\n/gm, "").trim()))
  .join("\n\n");
const starter = new URL("../../apps/agent/crates/cli/starter/protocol.d.ts", import.meta.url);
const docs = new URL("../../docs/api.md", import.meta.url);
const heading = "\n## All types\n";
const copies = [
  [
    starter,
    () => `// Everything that \`pocketop api\` takes and gives. You send \`Call\` and get \`Message\`.
// Made from the source of Pocketop. \`pocketop frontend new\` writes the one of your version.

${types}
`,
  ],
  [docs, (text) => `${text.split(heading)[0]}${heading}\n\`\`\`ts\n${types}\n\`\`\`\n`],
].map(([file, make]) => {
  const old = readFileSync(file, "utf8");
  const text = make(old);
  writeFileSync(file, text);
  return [file.pathname.split("/").at(-1), old === text];
});

if (process.argv.includes("--check")) {
  const after = read();
  const changed = [...new Set([...before.keys(), ...after.keys()])].filter(
    (name) => before.get(name) !== after.get(name),
  );
  changed.push(...copies.filter(([, isSame]) => !isSame).map(([name]) => name));
  if (changed.length > 0) {
    console.error(`out of date: ${changed.join(", ")}`);
    process.exit(1);
  }
}
