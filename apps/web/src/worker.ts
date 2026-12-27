/**
 * The worker of Cloudflare Pages. It runs only for `/ingest/*` (see `public/_routes.json`): it says whether
 * somebody has to be asked first, and passes usage data and crash reports on to PostHog without addresses.
 */
import collected from "@pocketop/telemetry/collected.json" with { type: "json" };
import { POSTHOG, SITE } from "./lib/site.ts";

// The EU with its outermost regions, the rest of the EEA, the United Kingdom with Gibraltar and the
// Crown Dependencies, Switzerland and India.
const ASKS = new Set(
  (
    "AT BE BG HR CY CZ DK EE FI FR DE GR HU IE IT LV LT LU MT NL PL PT RO SK SI ES SE " +
    "AX GF GP MQ MF RE YT IS LI NO GB GI JE GG IM CH IN"
  ).split(" "),
);

const NAMED = collected.collected.filter(({ from }) => from.includes("service"));
const EVENTS = new Set(NAMED.flatMap(({ events }) => events ?? []));
const PROPERTIES = new Set(NAMED.flatMap(({ properties }) => properties ?? []));
const EXCEPTION = new Set([
  "$exception_list",
  "$exception_level",
  "$exception_fingerprint",
  "$debug_images",
  "$exception_panic_file",
  "$exception_panic_line",
]);

/** The only headers that pass the proxy. So no cookie and no address gets through in either direction. */
const SENT = [
  "accept",
  "content-type",
  "content-encoding",
  "user-agent",
  // PostHog refuses what the SDK of the app sends without these.
  "posthog-sdk-info",
  "posthog-attempt",
  "posthog-request-id",
  "posthog-request-timestamp",
];
const RETURNED = ["content-type", "cache-control", "retry-after"];

/** What the SDKs need: where events go, the parts of posthog-js, and the settings of our own project. */
const OPEN = ["/e/", "/s/", "/i/v0/e/", "/batch/", "/i/v1/analytics/events", "/static/", `/array/${POSTHOG.token}/`];

// Cloudflare may name the visitor on the way out, so a made-up address takes that place.
const NOBODY = { "cf-connecting-ip": "0.0.0.0", "x-forwarded-for": "0.0.0.0" };

type Send = (url: string, init: RequestInit) => Promise<Response>;
type Incoming = Request & { cf?: { country?: string } };

export function regionOf(code: string | null | undefined) {
  // Cloudflare says XX when it does not know, and T1 for Tor.
  const country = code && code !== "XX" && code !== "T1" ? code : null;
  return { country, asks: !country || ASKS.has(country) };
}

const countryOf = (request: Incoming) => regionOf(request.headers.get("cf-ipcountry") ?? request.cf?.country);

async function bodyOf(request: Request, limit: number) {
  if (Number(request.headers.get("content-length")) > limit) return null;
  const body = await request.arrayBuffer();
  return body.byteLength > limit ? null : body;
}

const forward = (send: Send, url: string, init: RequestInit) =>
  send(url, { ...init, redirect: "manual", signal: AbortSignal.timeout(10_000) }).catch(() => null);

const answer = (status: number) => Response.json({}, { status });

/** The program sends Unix milliseconds. */
const time = (sent: unknown) =>
  typeof sent === "number" && Math.abs(sent) <= 8.64e15 ? new Date(sent).toISOString() : undefined;

/** An event of the program as PostHog gets it, or nothing when `collected.json` does not name it. */
function named(sent: unknown, country: string | null) {
  const { event, distinct_id, timestamp, uuid, properties } = (sent ?? {}) as Record<string, unknown>;
  if (typeof event !== "string" || !EVENTS.has(event) || typeof distinct_id !== "string") return [];
  const kept = Object.entries((properties ?? {}) as object).filter(
    ([name]) => PROPERTIES.has(name) || (event === "$exception" && EXCEPTION.has(name)),
  );
  return {
    event,
    distinct_id,
    timestamp: time(timestamp),
    uuid,
    properties: {
      ...Object.fromEntries(kept),
      country: country ?? undefined,
      $geoip_disable: true,
      $process_person_profile: false,
      $lib: "pocketop",
    },
  };
}

async function service(request: Incoming, send: Send) {
  if (request.method !== "POST") return answer(405);
  const body = await bodyOf(request, 256 * 1024);
  if (!body) return answer(413);
  let events: unknown;
  try {
    events = JSON.parse(new TextDecoder().decode(body)).events;
  } catch {}
  if (!Array.isArray(events) || events.length > 50) return answer(400);
  const { country } = countryOf(request);
  const batch = events.flatMap((each) => named(each, country));
  if (!batch.length) return answer(200);
  const taken = await forward(send, `${POSTHOG.api}/batch/`, {
    method: "POST",
    headers: { "content-type": "application/json", ...NOBODY },
    body: JSON.stringify({ api_key: POSTHOG.token, batch }),
  });
  return answer(taken?.ok ? 200 : 502);
}

export function target({ pathname, search }: URL) {
  const path = pathname.slice("/ingest".length);
  return `${/^\/(static|array)\//.test(path) ? POSTHOG.assets : POSTHOG.api}${path}${search}`;
}

/** For the PostHog SDKs of the website and the app. */
async function proxy(request: Request, send: Send) {
  if (!["GET", "HEAD", "POST", "OPTIONS"].includes(request.method)) return answer(405);
  const { pathname } = new URL(request.url);
  if (!OPEN.some((path) => pathname.startsWith(`/ingest${path}`))) return answer(404);
  // posthog-js splits recordings at 7 MB.
  const body = request.method === "POST" ? await bodyOf(request, 8 * 1024 * 1024) : undefined;
  if (body === null) return answer(413);
  const headers: Record<string, string> = { ...NOBODY };
  for (const name of SENT) {
    const value = request.headers.get(name);
    if (value) headers[name] = value;
  }
  // The SDK of the app says there for which project it is. Nothing else in it gets through.
  const project = `Bearer ${POSTHOG.token}`;
  if (request.headers.get("authorization") === project) headers.authorization = project;
  const response = await forward(send, target(new URL(request.url)), { method: request.method, headers, body });
  if (!response) return answer(502);
  const returned = new Headers();
  for (const name of RETURNED) {
    const value = response.headers.get(name);
    if (value) returned.set(name, value);
  }
  return new Response(response.body, { status: response.status, headers: returned });
}

export async function handle(request: Incoming, send: Send = fetch) {
  const { host, pathname } = new URL(request.url);
  // Previews and local runs answer the same, and keep what they get to themselves.
  if (host !== new URL(SITE).host) send = async () => answer(200);
  if (pathname === "/ingest/region") {
    return Response.json(countryOf(request), { headers: { "cache-control": "no-store" } });
  }
  return pathname === "/ingest/service" ? service(request, send) : proxy(request, send);
}

export default {
  fetch(request: Incoming, env: { ASSETS: { fetch(request: Request): Promise<Response> } }) {
    return new URL(request.url).pathname.startsWith("/ingest/") ? handle(request) : env.ASSETS.fetch(request);
  },
};
