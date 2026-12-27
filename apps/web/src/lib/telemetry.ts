/** Usage data and crash reports of this browser. posthog-js is only loaded once something is allowed. */
import type { PostHog, PostHogConfig } from "posthog-js";
import { useSyncExternalStore } from "react";
import { anything, askRegion, beforeSend, cleanUrl, type Consent, decide, NOTHING, parseConsent, type Prompt } from "#/lib/consent";
import { FILES, GITHUB, POSTHOG } from "#/lib/site";

const KEY = "pocketop-telemetry";
const SEEN = "pocketop-telemetry-seen";

/** `number` tells this browser apart, while something is sent. */
type State = { consent: Consent; prompt: Prompt; ready: boolean; number?: string };
const BEFORE: State = { consent: NOTHING, prompt: null, ready: false };

let state = BEFORE;
let started = false;
let posthog: PostHog | undefined;
let loading: Promise<void> | undefined;
let answer: ReturnType<typeof askRegion> | undefined;
const listeners = new Set<() => void>();

const region = () => (answer ??= askRegion());

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export const useTelemetry = () => useSyncExternalStore(subscribe, () => state, () => BEFORE);

function stored() {
  try {
    return parseConsent(localStorage.getItem(KEY));
  } catch {
    return null;
  }
}

function publish(next: State) {
  state = next;
  for (const listener of listeners) listener();
}

function set(consent: Consent, prompt: Prompt = null) {
  const before = state.consent;
  publish({ consent, prompt, ready: true });
  apply();
  // posthog-js tries again to send what has failed, also what was turned off since, and cannot be told
  // not to. That ends with the page. Without storage, a new page would turn it on again.
  const isLess = (before.usage && !consent.usage) || (before.crashes && !consent.crashes);
  if (posthog && isLess && JSON.stringify(stored()) === JSON.stringify(consent)) location.reload();
}

export function choose(consent: Consent) {
  try {
    localStorage.setItem(KEY, JSON.stringify(consent));
  } catch {}
  set(consent);
}

/** After "OK" on the notice. */
export function seen() {
  try {
    localStorage.setItem(SEEN, "1");
  } catch {}
  set(state.consent);
}

function wasSeen() {
  try {
    return localStorage.getItem(SEEN) !== null;
  } catch {
    return false;
  }
}

/** Decides what applies here. Runs once, in the browser. */
export async function start() {
  if (started) return;
  started = true;
  addEventListener("storage", ({ key }) => {
    const choice = key === KEY && stored();
    if (choice) set(choice);
  });
  addEventListener("click", downloaded, true);
  const { doNotTrack, globalPrivacyControl } = navigator as Navigator & { globalPrivacyControl?: boolean };
  const decision = await decide(stored(), doNotTrack === "1" || !!globalPrivacyControl, wasSeen(), async () => {
    await idle();
    return (await region()).asks;
  });
  if (!state.ready) set(decision.consent, decision.prompt);
}

const idle = () =>
  new Promise<void>((done) => {
    const wait = () =>
      "requestIdleCallback" in window ? requestIdleCallback(() => done(), { timeout: 2000 }) : setTimeout(done, 200);
    if (document.readyState === "complete") wait();
    else addEventListener("load", wait, { once: true });
  });

/** What the two switches mean for posthog-js. */
const options = ({ usage, crashes }: Consent) =>
  ({
    autocapture: usage,
    rageclick: usage,
    capture_pageview: usage && "history_change",
    capture_pageleave: usage,
    capture_dead_clicks: usage,
    capture_heatmaps: usage,
    capture_performance: { web_vitals: usage, network_timing: false },
    disable_session_recording: !usage,
    capture_exceptions: crashes,
    disable_persistence: !usage && !crashes,
  }) satisfies Partial<PostHogConfig>;

function apply() {
  const { consent } = state;
  posthog?.set_config(options(consent));
  if (!anything(consent)) {
    // A new random number next time.
    posthog?.reset(true);
    forget();
  } else if (posthog) {
    publish({ ...state, number: posthog.get_distinct_id() });
  } else {
    loading ??= load().finally(() => (loading = undefined));
  }
}

async function load() {
  await idle();
  const [{ default: client }, { country }] = await Promise.all([import("posthog-js"), region()]);
  if (!anything(state.consent)) return;
  // Recordings have the address of the page in every link.
  const { search } = new URL(cleanUrl(location.href));
  if (state.consent.usage && search !== location.search) {
    history.replaceState(history.state, "", location.pathname + search + location.hash);
  }
  client.init(POSTHOG.token, {
    api_host: "/ingest",
    ui_host: POSTHOG.ui,
    defaults: "2026-08-30",
    persistence: "localStorage",
    person_profiles: "identified_only",
    advanced_disable_feature_flags: true,
    disable_surveys: true,
    disable_product_tours: true,
    disable_conversations: true,
    disableDeviceModel: true,
    enable_recording_console_log: false,
    logs: { captureConsoleLogs: false },
    mask_personal_data_properties: true,
    // Nothing waits in a queue that would still be sent after somebody turned it off, or when the page
    // ends, see `set`.
    request_batching: false,
    session_recording: { maskAllInputs: true },
    // `collected.json` does not name these.
    property_denylist: ["$timezone", "$timezone_offset", "$browser_language", "$browser_language_prefix"],
    ...options(state.consent),
    before_send: (event) => event && beforeSend(event, state.consent, country),
  });
  posthog = client;
  publish({ ...state, number: client.get_distinct_id() });
}

/** Removes what posthog-js has stored, the random number included. */
function forget() {
  for (const name of ["localStorage", "sessionStorage"] as const) {
    try {
      for (const key of Object.keys(window[name])) if (/^(ph_|__ph)/.test(key)) window[name].removeItem(key);
    } catch {}
  }
}

export function track(event: "download" | "copied", properties: Record<string, string | undefined>) {
  posthog?.capture(event, properties);
}

function downloaded({ target }: MouseEvent) {
  const link = (target as Element).closest?.(`a[href^="${GITHUB}/releases/"][href*="/download/"]`);
  if (!link) return;
  const file = link.getAttribute("href")!.split("/").at(-1)!;
  track("download", { file, system: FILES.find(({ files }) => files.some(({ name }) => name === file))?.system });
}
