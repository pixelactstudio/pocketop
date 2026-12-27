import assert from "node:assert/strict";
import { test } from "node:test";
import {
  allows,
  askRegion,
  beforeSend,
  cleanUrl,
  decide,
  EVERYTHING,
  NOTHING,
  parseConsent,
  scrub,
} from "../src/lib/consent.ts";
import { SITE } from "../src/lib/site.ts";

test("a choice counts before a signal of the browser, and that before the region", async () => {
  const never = () => assert.fail("the region is not asked");
  const choice = { usage: false, crashes: true };
  assert.deepEqual(await decide(choice, true, false, never), { consent: choice, prompt: null });
  assert.deepEqual(await decide(null, true, true, never), { consent: NOTHING, prompt: null });
  assert.deepEqual(await decide(null, false, true, async () => true), { consent: NOTHING, prompt: "question" });
  assert.deepEqual(await decide(null, false, false, async () => false), { consent: EVERYTHING, prompt: "notice" });
  assert.deepEqual(await decide(null, false, true, async () => false), { consent: EVERYTHING, prompt: null });

  assert.deepEqual(parseConsent('{"usage":false,"crashes":true}'), choice);
  for (const stored of [null, "", "null", "{}", '{"usage":"no","crashes":false}', "yes"]) {
    assert.equal(parseConsent(stored), null, String(stored));
  }
});

test("without an answer about the region, people are asked", async () => {
  const unknown = { country: null, asks: true };
  assert.deepEqual(await askRegion(async () => Promise.reject(new Error("offline"))), unknown);
  assert.deepEqual(await askRegion(async () => new Response("<html>", { status: 404 })), unknown);
  assert.deepEqual(await askRegion(async () => new Response("<html>")), unknown);
  const answer = async () => Response.json({ country: "US", asks: false });
  assert.deepEqual(await askRegion(answer), { country: "US", asks: false });
});

test("each switch lets only its own events out, and only those that are named", () => {
  const usage = { usage: true, crashes: false };
  const crashes = { usage: false, crashes: true };
  for (const event of ["$pageview", "$pageleave", "$snapshot", "$autocapture", "$$heatmap", "download", "copied"]) {
    assert.ok(allows(usage, event) && !allows(crashes, event) && !allows(NOTHING, event), event);
  }
  assert.ok(allows(crashes, "$exception") && !allows(usage, "$exception"));
  for (const event of ["$identify", "$feature_flag_called", "$set", "screen", "service day", "$opt_in"]) {
    assert.ok(!allows(EVERYTHING, event), event);
  }
  assert.equal(beforeSend({ event: "$pageview", properties: {} }, NOTHING, "US"), null);
});

test("addresses lose their query and hash, but not their campaign", () => {
  assert.equal(cleanUrl(`${SITE}/download?token=1&utm_source=x#nightly`), `${SITE}/download?utm_source=x`);
  assert.equal(cleanUrl("/download"), "/download");

  const sent = beforeSend(
    {
      event: "$pageview",
      properties: { $current_url: `${SITE}/?q=secret`, $session_entry_ph_keyword: "a", nested: [{ [`${SITE}/a?b=c`]: "https://x.example/?q=1" }] },
      $set_once: { $initial_current_url: `${SITE}/?q=secret` },
    },
    EVERYTHING,
    "DE",
  )!;
  assert.deepEqual(sent.properties, {
    $current_url: `${SITE}/`,
    nested: [{ [`${SITE}/a`]: "https://x.example/" }],
    $geoip_disable: true,
    country: "DE",
  });
  assert.equal(sent.$set_once, undefined);

  const data = [{ type: 4, data: { href: `${SITE}/?q=1` } }, { type: 3, data: { href: "?page=2" } }];
  const recording = beforeSend({ event: "$snapshot", properties: { $snapshot_data: data } }, EVERYTHING, null)!;
  assert.deepEqual(recording.properties.$snapshot_data, [{ type: 4, data: { href: `${SITE}/` } }, data[1]]);
  assert.ok(!("country" in recording.properties));
});

test("messages of errors lose what could be private", () => {
  const messages: [string, string][] = [
    [`Cannot read "secret" of 'x' in \`y\``, "Cannot read … of … in …"],
    ["can't find it: 'my file'", "can't find it: …"],
    [`Unexpected token '<', "<!DOCTYPE "... is not valid JSON`, "Unexpected token …, …... is not valid JSON"],
    ['cut off "half a secr', "cut off …"],
    ["no file /home/ada/notes.txt today", "no file <path>"],
    ["open C:\\Users\\Ada\\x.log failed", "open <path>"],
    ["no /home/ada/My Files/x y.txt: denied", "no <path>: denied"],
    ["mail ada@example.com now", "mail <email> now"],
    ["to 192.168.1.20 and fe80::1ff:fe23:4567:890a", "to <address> and <address>"],
    ["GET https://intranet.example/a?b=1 failed", "GET <url> failed"],
    [`at ${SITE}/assets/index-1.js:3:14`, `at ${SITE}/assets/index-1.js:3:14`],
    ["at chrome-extension://abc/content.js", "at <url>"],
  ];
  for (const [message, expected] of messages) assert.equal(scrub(message), expected, message);

  const sent = beforeSend(
    {
      event: "$exception",
      properties: {
        $exception_list: [
          {
            type: "TypeError",
            value: "no 'password'",
            stacktrace: { frames: [{ filename: "file:///home/ada/a.js", lineno: 1 }] },
          },
        ],
        $exception_steps: [{ message: "typed something" }],
        $browser: "Firefox",
        $current_url: `${SITE}/download`,
        $referrer: "https://search.example/",
        $session_id: "1",
      },
    },
    EVERYTHING,
    "US",
  )!;
  assert.deepEqual(sent.properties.$exception_list, [
    { type: "TypeError", value: "no …", stacktrace: { frames: [{ filename: "<url>", lineno: 1 }] } },
  ]);
  // Pages and visits have a switch of their own.
  assert.deepEqual(Object.keys(sent.properties).sort(), ["$browser", "$exception_list", "$geoip_disable", "country"]);
});
