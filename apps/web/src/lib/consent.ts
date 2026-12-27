/** What may be sent from the website, and what is taken out of it first. Nothing here needs a browser. */
import collected from "@pocketop/telemetry/collected.json" with { type: "json" };
import { SITE } from "./site.ts";

export type Consent = { usage: boolean; crashes: boolean };
/** Whether the person is asked first, or told that it is on. */
export type Prompt = "question" | "notice" | null;

export const NOTHING: Consent = { usage: false, crashes: false };
export const EVERYTHING: Consent = { usage: true, crashes: true };

export const anything = ({ usage, crashes }: Consent) => usage || crashes;

export function parseConsent(stored: string | null): Consent | null {
  try {
    const { usage, crashes } = JSON.parse(stored!);
    return typeof usage === "boolean" && typeof crashes === "boolean" ? { usage, crashes } : null;
  } catch {
    return null;
  }
}

/**
 * A choice of the person counts first, then what the browser asks for, and only then where it is. Whoever
 * has `seen` the notice has not chosen anything, and gets the question in a country that wants one.
 */
export async function decide(
  stored: Consent | null,
  signalled: boolean,
  seen: boolean,
  asks: () => Promise<boolean>,
): Promise<{ consent: Consent; prompt: Prompt }> {
  if (stored) return { consent: stored, prompt: null };
  if (signalled) return { consent: NOTHING, prompt: null };
  return (await asks()) ? { consent: NOTHING, prompt: "question" } : { consent: EVERYTHING, prompt: seen ? null : "notice" };
}

/** See `src/worker.ts`. Without an answer, the person is asked. */
export async function askRegion(get: typeof fetch = fetch) {
  try {
    const response = await get("/ingest/region");
    if (!response.ok) throw new Error();
    const { country, asks } = await response.json();
    return { country: typeof country === "string" ? country : null, asks: asks !== false };
  } catch {
    return { country: null, asks: true };
  }
}

const WEBSITE = collected.collected.filter(({ from }) => from.includes("website"));

/** Whether `collected.json` names this event for the website, under a switch that is on. */
export const allows = (consent: Consent, event: string) =>
  WEBSITE.some((entry) => entry.events?.includes(event) && consent[entry.switch as keyof Consent]);

/** Without the query and the hash, but with the campaign that led here. */
export function cleanUrl(text: string) {
  if (!/^https?:\/\//.test(text) || !URL.canParse(text)) return text;
  const url = new URL(text);
  for (const name of [...url.searchParams.keys()]) if (!name.startsWith("utm_")) url.searchParams.delete(name);
  url.hash = "";
  return url.href;
}

// An apostrophe inside a word, as in "can't", does not start or end a quotation.
const QUOTED = /"(?:\\.|[^"\\])*(?:"|$)|`[^`]*(?:`|$)|(?<!\w)'[^]*?(?:'(?!\w)|$)|[“«‘][^]*?(?:[”»]|’(?!\w)|$)/g;
const PRIVATE = new RegExp(
  [
    /(?<url>\b(?:[a-z][\w+.-]*:\/\/|data:|blob:)[^\s<>()]+)/,
    /(?<email>[\w.+-]+(?:@|%40)[\w-]+(?:\.[\w-]+)+)/,
    // Names of files can have spaces, so each path goes up to the next colon, or to the end.
    /(?<path>(?:\b[A-Za-z]:\\|\\\\|(?<![\w<])(?:~|\.{1,2})?\/)[^]+?(?=: |$))/,
    /(?<address>\b(?:\d{1,3}\.){3}\d{1,3}\b|(?<![\w:])(?:[\da-fA-F]{0,4}:){2,7}[\da-fA-F]{0,4}(?![\w:]))/,
  ]
    .map((part) => part.source)
    .join("|"),
  "g",
);

/** Takes file paths, foreign addresses and everything in quotation marks out of a message. */
export function scrub(text: string) {
  return text.replace(QUOTED, "…").replace(PRIVATE, (found, ...rest) => {
    const groups: Record<string, string | undefined> = rest.at(-1);
    if (!groups.url) return `<${Object.keys(groups).find((name) => groups[name])}>`;
    // The places in our own files stay, with their line.
    return found.startsWith(`${SITE}/`) ? found.replace(/[?#][^:]*/, "") : "<url>";
  });
}

function clean(value: unknown): unknown {
  if (typeof value === "string") return cleanUrl(value);
  if (Array.isArray(value)) return value.map(clean);
  if (!value || typeof value !== "object") return value;
  // Heatmaps have addresses as names.
  return Object.fromEntries(Object.entries(value).map(([name, each]) => [cleanUrl(name), clean(each)]));
}

type Exception = { value?: string; stacktrace?: { frames?: { filename?: string }[] } };

function scrubException({ value, stacktrace, ...exception }: Exception) {
  return {
    ...exception,
    value: value && scrub(value),
    stacktrace: stacktrace && {
      ...stacktrace,
      frames: stacktrace.frames?.map((frame) => ({ ...frame, filename: frame.filename && scrub(frame.filename) })),
    },
  };
}

/** What a crash report has, as `collected.json` describes it. Not the page, nor what led there. */
const CRASH = new Set([
  "token",
  "distinct_id",
  "$insert_id",
  "$lib",
  "$lib_version",
  "$os",
  "$os_version",
  "$browser",
  "$browser_version",
  "$process_person_profile",
  "$exception_list",
  "$exception_level",
]);

type Captured = { event: string; properties: Record<string, any>; $set?: object; $set_once?: object };

/** The last look at an event of posthog-js before it leaves, or nothing when it must not. */
export function beforeSend<E extends Captured>(captured: E, consent: Consent, country: string | null): E | null {
  const { event } = captured;
  if (!allows(consent, event)) return null;
  let properties = captured.properties;
  if (event === "$snapshot") {
    // A recording is the page itself. Only its notes about the address (types 4 and 5) are cleaned.
    const data = properties.$snapshot_data;
    const note = (each: { type?: number }) => (each.type === 4 || each.type === 5 ? clean(each) : each);
    properties = { ...properties, $snapshot_data: Array.isArray(data) ? data.map(note) : data };
  } else {
    properties = clean(properties) as Record<string, any>;
    // What somebody typed into the search engine that led here.
    for (const name of Object.keys(properties)) if (name.includes("ph_keyword")) delete properties[name];
  }
  if (event === "$exception") {
    properties = Object.fromEntries(Object.entries(properties).filter(([name]) => CRASH.has(name)));
    properties.$exception_list = properties.$exception_list?.map(scrubException);
  }
  return {
    ...captured,
    properties: { ...properties, $geoip_disable: true, ...(country && { country }) },
    // Nothing is ever kept about a person.
    $set: undefined,
    $set_once: undefined,
  };
}
