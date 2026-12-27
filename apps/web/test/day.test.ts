import assert from "node:assert/strict";
import { test } from "node:test";
import { clock, hour, LAST, MOMENTS, ran } from "../src/lib/day.ts";
import { TOTAL, USAGE } from "../src/lib/usage.ts";

test("the questions lead to the program that is the answer", () => {
  assert.deepEqual(
    MOMENTS.map(({ at, metric }) => [clock(at), ran(at, metric)[0]!.name]),
    [
      ["03:12", "ffmpeg"],
      ["02:52", "restic"],
      ["08:08", "ffmpeg"],
    ],
  );
});

test("every moment has programs, and none uses more than there is", () => {
  for (let at = 0; at <= LAST; at++) {
    const uses = ran(at, "cpu");
    assert.equal(uses.length, 5);
    assert.ok(uses.every(({ cpu, network, disk }) => cpu >= 0 && network >= 0 && disk >= 0));
    assert.ok(uses.reduce((sum, { cpu }) => sum + cpu, 0) <= 32, clock(at));
  }
  assert.equal(clock(hour(12)), "12:00");
});

test("every way to count the network use has the same total", () => {
  for (const [group, rows] of Object.entries(USAGE)) {
    assert.equal(rows.reduce((sum, [, , used]) => sum + used, 0), TOTAL, group);
    assert.equal(rows[0]![2], Math.max(...rows.map(([, , used]) => used)), `${group} starts with the most`);
  }
});
