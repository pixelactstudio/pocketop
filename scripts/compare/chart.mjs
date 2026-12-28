// Draws the picture in docs/performance.md from the raw results.
//
//   node scripts/compare/chart.mjs > docs/images/weight.svg

import { readFileSync } from "node:fs";

const { results } = JSON.parse(readFileSync(new URL("results-2026-12-28.json", import.meta.url), "utf8"));

/** The middle one of the runs that count, in percent of one core and in MB. */
function middle(name) {
  const runs = results[name].runs.filter((run) => !run.disturbed);
  const of = (key) => runs.map((run) => run[key]).toSorted((a, b) => a - b)[runs.length >> 1];
  return [of("cpu"), of("private") / 2 ** 20];
}

const [WIDTH, HEIGHT] = [1000, 740];
const [LEFT, RIGHT, TOP, BOTTOM] = [96, 972, 124, 640];
const along = (value, from, to) => Math.log(value / from) / Math.log(to / from);
const x = (percent) => LEFT + along(percent, 0.0006, 12) * (RIGHT - LEFT);
const y = (memory) => BOTTOM - along(memory, 0.7, 220) * (BOTTOM - TOP);

// Name in the results, label, note, where the label is, and what kind of dot it has.
const DOTS = [
  ["pocketop-service-600s", "", "10 min", "below", "ours"],
  ["pocketop-service-60s", "", "1 min", "below", "ours"],
  ["pocketop-service", "Pocketop", "as installed", "before", "ours large"],
  ["pocketop-service-10s", "", "10 s", "below", "ours"],
  ["atop-service", "atop", "10 min", "above", ""],
  ["atop-service-10s", "", "10 s", "above", ""],
  ["beszel", "Beszel", "1 min", "above", ""],
  ["netdata", "Netdata", "1 s", "left", ""],
  ["pocketop-list", "Pocketop", "", "left", "ours large open"],
  ["pocketop-list-with-service", "", "with its service", "left", "ours open"],
  ["btop-1s", "btop", "", "right", "open"],
  ["bottom", "bottom", "", "above", "open"],
  ["htop-1s", "htop", "", "right", "open"],
  ["atop-1s", "atop", "", "right", "open"],
  ["glances-1s", "Glances", "", "left", "open"],
];
// The same tool, looking more and more often, or with its service.
const LINES = [
  ["ours", "pocketop-service-600s", "pocketop-service-60s", "pocketop-service", "pocketop-service-10s"],
  ["ours", "pocketop-list", "pocketop-list-with-service"],
  ["", "atop-service", "atop-service-10s"],
];

const point = (name) => {
  const [percent, memory] = middle(name);
  return [x(percent), y(memory)].map((value) => Number(value.toFixed(1)));
};
const LABEL = {
  above: [0, -20, "middle"],
  before: [14, -24, "end"],
  below: [0, 32, "middle"],
  left: [-20, 6, "end"],
  right: [18, 6, "start"],
};

const lines = [
  `<svg xmlns="http://www.w3.org/2000/svg" width="${WIDTH}" height="${HEIGHT}" viewBox="0 0 ${WIDTH} ${HEIGHT}" role="img">`,
  "<title>Processor time and memory of each tool</title>",
  `<style>
svg { --back: #f4f4f4; --line: #dcdcdc; --text: #161616; --quiet: #5f5f5f; --other: #8a8a8a; --ours: #1c69d0; font: 21px ui-sans-serif, system-ui, sans-serif }
@media (prefers-color-scheme: dark) { svg { --back: #1f1f1f; --line: #353535; --text: #fafafa; --quiet: #a9a9a9; --other: #969696; --ours: #58a0f2 } }
text { fill: var(--quiet); stroke: var(--back); stroke-width: 6; paint-order: stroke } .name { fill: var(--text); font-weight: 600 } .grid { stroke: var(--line) } .way { fill: none; stroke: var(--other); stroke-width: 2; stroke-dasharray: 2 6; stroke-linecap: round }
circle { fill: var(--other); stroke: var(--back); stroke-width: 3 } .open { fill: var(--back); stroke: var(--other); stroke-width: 5 }
circle.ours { fill: var(--ours) } circle.ours.open { fill: var(--back); stroke: var(--ours) } .way.ours { stroke: var(--ours) } .name.ours { fill: var(--ours) }
</style>`,
  `<rect width="${WIDTH}" height="${HEIGHT}" rx="24" fill="var(--back)"/>`,
  `<circle cx="${LEFT + 8}" cy="46" r="8"/><text x="${LEFT + 26}" y="52">records, as often as it says</text>`,
  `<circle cx="${LEFT + 348}" cy="46" r="7" class="open"/><text x="${LEFT + 366}" y="52">on the screen, every second</text>`,
];
for (const percent of [0.001, 0.01, 0.1, 1, 10]) {
  const at = x(percent).toFixed(1);
  lines.push(`<path class="grid" d="M${at} ${TOP}V${BOTTOM}"/><text x="${at}" y="${BOTTOM + 30}" text-anchor="middle">${percent}%</text>`);
}
for (const memory of [1, 10, 100]) {
  const at = y(memory).toFixed(1);
  lines.push(`<path class="grid" d="M${LEFT} ${at}H${RIGHT}"/><text x="${LEFT - 12}" y="${Number(at) + 6}" text-anchor="end">${memory} MB</text>`);
}
lines.push(`<text x="${LEFT}" y="${BOTTOM + 66}">Processor time, percent of one core</text><text x="${LEFT}" y="${TOP - 18}">Memory</text>`);
lines.push(`<text x="${RIGHT}" y="${BOTTOM + 66}" text-anchor="end">Left and down is lighter. Each step is ×10.</text>`);
for (const [kind, ...names] of LINES) lines.push(`<path class="way ${kind}" d="M${names.map((name) => point(name).join(" ")).join("L")}"/>`);
for (const [name, label, note, side, kind] of DOTS) {
  const [across, down] = point(name);
  const [dx, dy, anchor] = LABEL[side];
  const ours = kind.includes("ours") ? " ours" : "";
  lines.push(`<circle cx="${across}" cy="${down}" r="${kind.includes("large") ? 11 : 8}" class="${kind}"/>`);
  lines.push(
    `<text x="${across + dx}" y="${down + dy}" text-anchor="${anchor}"><tspan class="name${ours}">${label}</tspan>${label && note ? " " : ""}${note}</text>`,
  );
}
console.log([...lines, "</svg>"].join("\n"));
