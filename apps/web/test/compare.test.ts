import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { BOTH, COSTS } from "../src/lib/compare.ts";

const file = (path: string) => fileURLToPath(new URL(`../../../${path}`, import.meta.url));

test("the comparison shows what was measured", () => {
  const { results } = JSON.parse(readFileSync(file("scripts/compare/results-2026-12-28.json"), "utf8"));
  const middle = (name: string, key: string): number => {
    const runs = results[name].runs.filter((run: any) => !run.disturbed);
    assert.equal(runs.length, 3, name);
    return runs.map((run: any) => run[key]).toSorted((a: number, b: number) => a - b)[1];
  };
  for (const of of [...COSTS.map(({ of }) => of), { Pocketop: BOTH }]) {
    for (const [tool, { cpu, memory, from }] of Object.entries(of)) {
      assert.ok(from.startsWith(tool.toLowerCase()), `${tool}: ${from}`);
      assert.equal(cpu, Number(middle(from, "cpu").toPrecision(cpu < 0.01 ? 1 : 2)), from);
      const measured = middle(from, "private") / 2 ** 20;
      assert.equal(memory, Number(measured.toFixed(measured < 10 ? 1 : 0)), from);
    }
  }
});

test("the picture in the docs is drawn from the results", () => {
  const drawn = execFileSync(process.execPath, [file("scripts/compare/chart.mjs")], { encoding: "utf8" });
  assert.equal(drawn, readFileSync(file("docs/images/weight.svg"), "utf8").replaceAll("\r\n", "\n"));
});
