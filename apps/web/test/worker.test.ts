import assert from "node:assert/strict";
import { test } from "node:test";
import { POSTHOG, SITE } from "../src/lib/site.ts";
import { handle, regionOf, target } from "../src/worker.ts";

test("people are asked in the EU, the EEA, the UK, Switzerland, India and where nobody knows", () => {
  const eu = "AT BE BG HR CY CZ DK EE FI FR DE GR HU IE IT LV LT LU MT NL PL PT RO SK SI ES SE".split(" ");
  assert.equal(eu.length, 27);
  const outermost = ["AX", "GF", "GP", "MQ", "MF", "RE", "YT"];
  for (const code of [...eu, ...outermost, "IS", "LI", "NO", "GB", "GI", "JE", "GG", "IM", "CH", "IN"]) {
    assert.deepEqual(regionOf(code), { country: code, asks: true }, code);
  }
  for (const code of ["US", "CA", "BR", "AU", "JP", "CN", "ZA", "RU", "TR"]) {
    assert.deepEqual(regionOf(code), { country: code, asks: false }, code);
  }
  for (const code of [undefined, null, "", "XX", "T1"]) {
    assert.deepEqual(regionOf(code), { country: null, asks: true }, String(code));
  }
});

/** Runs the worker, and keeps what it would have sent on. */
async function run(path: string, init: RequestInit = {}, host = SITE, status = 200) {
  const sent: { url: string; init: RequestInit }[] = [];
  const response = await handle(new Request(host + path, init), async (url, init) => {
    sent.push({ url, init });
    return new Response("{}", { status, headers: { "set-cookie": "a=1", "content-type": "application/json" } });
  });
  return { response, sent };
}

/** What a browser or the program brings along, which must not get any further. */
const PERSONAL = {
  "cf-connecting-ip": "203.0.113.7",
  "cf-ipcountry": "DE",
  "x-forwarded-for": "203.0.113.7",
  "x-real-ip": "203.0.113.7",
  "true-client-ip": "203.0.113.7",
  forwarded: "for=203.0.113.7",
  cookie: "session=1",
  authorization: "Bearer x",
  origin: "https://example.com",
  referer: "https://example.com/",
};

const event = (name: string, properties: object) => ({
  event: name,
  distinct_id: "random",
  timestamp: Date.UTC(2026, 11, 27, 10),
  uuid: "0190",
  properties,
});

const post = (events: unknown) => ({ method: "POST", headers: PERSONAL, body: JSON.stringify({ events }) });

test("the region is that of Cloudflare", async () => {
  const { response, sent } = await run("/ingest/region", { headers: { "cf-ipcountry": "DE" } });
  assert.deepEqual(await response.json(), { country: "DE", asks: true });
  assert.equal(response.headers.get("cache-control"), "no-store");
  assert.equal(sent.length, 0);
});

test("the program gets only named events and properties through, without any address", async () => {
  const { response, sent } = await run(
    "/ingest/service",
    post([
      event("screen", { screen: "disks", country: "US", $ip: "203.0.113.7", hostname: "tower", $exception_list: [] }),
      event("$exception", { $exception_list: [1], program: "cli", command_line: "secret" }),
      event("$identify", {}),
      event("$pageview", {}),
      null,
    ]),
  );
  assert.equal(response.status, 200);
  assert.equal(sent.length, 1);
  assert.equal(sent[0]!.url, `${POSTHOG.api}/batch/`);
  assert.deepEqual(sent[0]!.init.headers, {
    "content-type": "application/json",
    "cf-connecting-ip": "0.0.0.0",
    "x-forwarded-for": "0.0.0.0",
  });
  const body = JSON.parse(sent[0]!.init.body as string);
  assert.equal(body.api_key, POSTHOG.token);
  const added = { country: "DE", $geoip_disable: true, $process_person_profile: false, $lib: "pocketop" };
  const timestamp = "2026-12-27T10:00:00.000Z";
  assert.deepEqual(body.batch, [
    { ...event("screen", { screen: "disks", ...added }), timestamp },
    { ...event("$exception", { $exception_list: [1], program: "cli", ...added }), timestamp },
  ]);
});

test("the program is told about limits and failures", async () => {
  const one = event("screen", {});
  assert.equal((await run("/ingest/service", { method: "GET" })).response.status, 405);
  assert.equal((await run("/ingest/service", post(Array(51).fill(one)))).response.status, 400);
  assert.equal((await run("/ingest/service", { method: "POST", body: "no" })).response.status, 400);
  const large = post([event("screen", { screen: "x".repeat(256 * 1024) })]);
  assert.equal((await run("/ingest/service", large)).response.status, 413);
  assert.equal((await run("/ingest/service", post([one]), SITE, 500)).response.status, 502);
});

test("the SDKs reach PostHog without cookies or addresses", async () => {
  assert.equal(target(new URL(`${SITE}/ingest/static/recorder.js?v=1`)), `${POSTHOG.assets}/static/recorder.js?v=1`);
  assert.equal(target(new URL(`${SITE}/ingest/array/key/config`)), `${POSTHOG.assets}/array/key/config`);
  assert.equal(target(new URL(`${SITE}/ingest/e/?ip=0`)), `${POSTHOG.api}/e/?ip=0`);

  const headers = { ...PERSONAL, "content-type": "text/plain", "user-agent": "browser" };
  const { response, sent } = await run("/ingest/s/", { method: "POST", headers, body: "data" });
  assert.deepEqual(sent[0]!.init.headers, {
    "cf-connecting-ip": "0.0.0.0",
    "x-forwarded-for": "0.0.0.0",
    "content-type": "text/plain",
    "user-agent": "browser",
  });
  assert.equal(sent[0]!.init.redirect, "manual");
  assert.equal(response.headers.get("set-cookie"), null);
  assert.equal(response.headers.get("content-type"), "application/json");

  const project = {
    authorization: `Bearer ${POSTHOG.token}`,
    "posthog-sdk-info": "posthog-react-native/5.5.0",
    "posthog-attempt": "1",
    "posthog-request-id": "1",
    "posthog-request-timestamp": "2026-12-27T10:00:00Z",
  };
  const app = await run("/ingest/i/v1/analytics/events", { method: "POST", headers: project, body: "{}" });
  assert.equal(app.sent[0]!.url, `${POSTHOG.api}/i/v1/analytics/events`);
  const passed = app.sent[0]!.init.headers as Record<string, string>;
  for (const [name, value] of Object.entries(project)) assert.equal(passed[name], value, name);

  for (const path of ["/api/projects/", "/array/phc_other/config.js", "/flags/", "//evil.example/", "/"]) {
    const { response, sent } = await run(`/ingest${path}`);
    assert.deepEqual([response.status, sent.length], [404, 0], path);
  }

  assert.equal((await run("/ingest/e/", { method: "PUT" })).response.status, 405);
  const large = { method: "POST", body: "x".repeat(8 * 1024 * 1024 + 1) };
  assert.equal((await run("/ingest/s/", large)).response.status, 413);
});

test("previews answer the same and forward nothing", async () => {
  const preview = "https://branch.pocketop.pages.dev";
  for (const [path, init] of [["/ingest/service", post([event("screen", {})])], ["/ingest/e/", post([])]] as const) {
    const { response, sent } = await run(path, init, preview);
    assert.equal(response.status, 200, path);
    assert.equal(sent.length, 0, path);
  }
});
