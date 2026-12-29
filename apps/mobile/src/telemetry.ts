// Usage data and crash reports of this app. A client is only made when something is allowed, and only
// the screens start this, never the task in the background.
import Constants from 'expo-constants';
import { PostHog, PostHogPersistedProperty } from 'posthog-react-native';
import { useSyncExternalStore } from 'react';
import { AppState, Platform } from 'react-native';
import { splitHost } from '@pocketop/client/link.ts';

import phone from '../modules/pocketop-phone/index.ts';
import { Kept } from './lib/storage.ts';
import {
  ACTIONS,
  allowed,
  checkConsent,
  filtered,
  isDue,
  regionFrom,
  switches,
  type Consent,
  type Switches,
} from './lib/telemetry.ts';
import { followActions, getMachines } from './machines.ts';
import { getSettings } from './settings.ts';
import { storage, useKept } from './storage.ts';

const HOST = 'https://pocketop.damnlabs.com/ingest';
/** Public: it can only send. */
const TOKEN = 'phc_vsxib85P8DqsUWmbNmJ7mMHVKLQvrTuvVijnjYbiY2vc';
/** The file with what waits to be sent, and the random number. */
const QUEUE = 'posthog';

const kept = new Kept(storage, 'telemetry', checkConsent);

export const useConsent = (): Consent => useKept(kept);

export function changeConsent(change: (consent: Consent) => Consent): void {
  kept.set(change(kept.get()));
}

class Client extends PostHog {
  /** Only events leave the phone. The SDK would also load its remote config, which cannot be turned off. */
  override fetch(...[url, options]: Parameters<PostHog['fetch']>) {
    const { usage, crashes } = allowed(kept.get(), Date.now());
    const isEvents = [`${HOST}/i/v1/analytics/events`, `${HOST}/batch/`].some((path) => url.startsWith(path));
    return (usage || crashes) && isEvents ? super.fetch(url, options) : Promise.reject(new Error('Not sent'));
  }
}

let running: { client: Client; drop(): void } | null = null;
let before: Switches = { usage: false, crashes: false };
let screen = 'index';

/** Where the SDK keeps its things. Nothing is written any more after `drop`. */
function queueStorage() {
  let texts: Record<string, string> = {};
  try {
    texts = JSON.parse(storage.read(QUEUE) ?? '{}');
  } catch {
    // Then it starts empty.
  }
  let isDropped = false;
  return {
    getItem: (key: string) => texts[key] ?? null,
    setItem(key: string, text: string) {
      if (isDropped) return;
      texts[key] = text;
      storage.write(QUEUE, JSON.stringify(texts));
    },
    drop() {
      isDropped = true;
      storage.remove(QUEUE);
    },
  };
}

function open(): void {
  const queue = queueStorage();
  const client = new Client(TOKEN, {
    host: HOST,
    customStorage: queue,
    // Else the SDK collects what `before_send` would drop again.
    customAppProperties: {},
    captureAppLifecycleEvents: false,
    disableRemoteFeatureFlags: true,
    preloadFeatureFlags: false,
    sendFeatureFlagEvent: false,
    disableSurveys: true,
    enableSessionReplay: false,
    setDefaultPersonProperties: false,
    personProfiles: 'never',
    disableGeoip: true,
    capturePushNotificationSubscriptions: false,
    capturePushNotificationOpened: false,
    errorTracking: { autocapture: { uncaughtExceptions: true, unhandledRejections: true, console: false } },
    before_send: (event) => event && filtered(event, allowed(kept.get(), Date.now()), common(), names()),
  });
  running = { client, drop: queue.drop };
  client.capture('app opened');
  client.capture('screen', { screen });
  // What the last run left, such as the report of a crash. The SDK would wait for half a minute, which
  // an app that crashes at every start does not live for.
  client.flush().catch(() => {});
}

const phoneNumber = (): string | null => running?.client.getDistinctId() || null;

/** The random number of this phone, while something is sent. It changes with the switches. */
export const usePhoneNumber = (): string | null => useSyncExternalStore(kept.subscribe, phoneNumber);

/** Ends the client, and throws away what waits to be sent and the random number. */
function forget(): void {
  const old = running;
  running = null;
  if (!old) return storage.remove(QUEUE);
  old.client.setPersistedProperty(PostHogPersistedProperty.Queue, null);
  void old.client.optOut();
  old.drop();
  old.client.shutdown().catch(() => {});
}

/** Brings the client in line with the switches. */
function apply(): void {
  const consent = kept.get();
  const on = switches(consent);
  if (!on.usage && !on.crashes) {
    forget();
  } else {
    // What waits for a switch that was turned off must not go out.
    if ((before.usage && !on.usage) || (before.crashes && !on.crashes)) {
      if (running) running.client.setPersistedProperty(PostHogPersistedProperty.Queue, null);
      else storage.remove(QUEUE);
    }
    const may = allowed(consent, Date.now());
    if (!running && (may.usage || may.crashes)) open();
  }
  before = on;
}

let isAsking = false;

/** Asks the server, at most once a day, where the phone is. Nothing about the phone goes with it. */
async function locate(): Promise<void> {
  if (isAsking || !isDue(kept.get(), Date.now())) return;
  isAsking = true;
  const abort = new AbortController();
  const timer = setTimeout(() => abort.abort(), 10_000);
  try {
    const response = await fetch(`${HOST}/region`, { signal: abort.signal });
    const region = response.ok ? regionFrom(await response.json()) : null;
    if (region) changeConsent((consent) => ({ ...consent, ...region, checked: Date.now() }));
  } catch {
    // No network. Then at a later start.
  }
  clearTimeout(timer);
  isAsking = false;
}

/** What goes with every event, as far as collected.json names it for the switch of the event. */
function common(): Record<string, unknown> {
  const { theme, lock, tell } = getSettings();
  const { Release, Model } = Platform.constants as { Release?: string; Model?: string };
  return {
    program: 'app',
    os: 'Android',
    os_version: Release,
    phone_model: Model,
    version: Constants.expoConfig?.version,
    theme,
    lock,
    notifications: tell.on && phone.messages().allowed,
    widgets: phone.widgetKinds(),
    machines: getMachines().length,
    country: kept.get().country,
  };
}

/** What the message of an error must not give away. */
const names = (): string[] =>
  getMachines().flatMap(({ machine, connection }) => [
    machine.name,
    ...machine.tags,
    connection.state.hostName,
    ...machine.hosts.map((host) => splitHost(host)?.host ?? host),
  ]);

/** `name` is a route pattern, see `screenName`. */
export function screenShown(name: string): void {
  screen = name;
  running?.client.capture('screen', { screen });
}

/** For what React has caught, which the SDK does not see. */
export function reportCrash(error: unknown): void {
  running?.client.captureException(error);
}

/** For the layout of the app. Returns a function that ends this. */
export function startTelemetry(): () => void {
  // Development builds send nothing, not even the question where they are.
  if (__DEV__) return () => {};
  followActions((type) => {
    const action = ACTIONS[type];
    if (action) running?.client.capture('action', { action });
  });
  const opened = async () => {
    const had = running;
    apply();
    await locate();
    // A new client has already counted this one.
    if (had && running === had) had.client.capture('app opened');
  };
  const unsubscribe = kept.subscribe(apply);
  const subscription = AppState.addEventListener('change', (state) => {
    if (state === 'active') void opened();
  });
  void opened();
  return () => {
    unsubscribe();
    subscription.remove();
  };
}
