// What this app sends to the makers of Pocketop, and when. What there is to send stands in
// packages/telemetry/collected.json, which the website shows too.
import collected from '@pocketop/telemetry/collected.json' with { type: 'json' };

export type Switches = { usage: boolean; crashes: boolean };

export type Consent = Switches & {
  /** Somebody has decided. Otherwise the country does. */
  chosen: boolean;
  /** Whether to ask first where the phone is, as the server said last. Null before it has. */
  asks: boolean | null;
  country: string | null;
  /** When the server said that. */
  checked: number | null;
  /** The notice was seen. */
  told: boolean;
  /** The question was closed without an answer. That is no consent, but it does not come back. */
  asked: boolean;
};

const OFF: Switches = { usage: false, crashes: false };
const DAY = 86_400_000;

export function checkConsent(value: unknown): Consent {
  const saved = (typeof value === 'object' && value !== null ? value : {}) as Record<string, unknown>;
  return {
    usage: saved.usage === true,
    crashes: saved.crashes === true,
    chosen: saved.chosen === true,
    asks: typeof saved.asks === 'boolean' ? saved.asks : null,
    country: typeof saved.country === 'string' ? saved.country : null,
    checked: typeof saved.checked === 'number' ? saved.checked : null,
    told: saved.told === true,
    asked: saved.asked === true,
  };
}

/** The two switches. Without a choice, they are on where nobody has to be asked. */
export function switches({ usage, crashes, chosen, asks }: Consent): Switches {
  if (chosen) return { usage, crashes };
  return asks === false ? { usage: true, crashes: true } : OFF;
}

const isStale = ({ checked }: Consent, now: number) => checked === null || Math.abs(now - checked) >= DAY;

/** What may be sent now. Without a choice, the server has to have said within a day where the phone is. */
export const allowed = (consent: Consent, now: number): Switches =>
  consent.chosen || !isStale(consent, now) ? switches(consent) : OFF;

/** Whether to ask the server again where the phone is. With both turned off, nothing is asked. */
export const isDue = (consent: Consent, now: number): boolean =>
  (!consent.chosen || consent.usage || consent.crashes) && isStale(consent, now);

/** The answer of `/ingest/region`, or null when it is none. */
export function regionFrom(value: unknown): Pick<Consent, 'asks' | 'country'> | null {
  const { asks, country } = (value ?? {}) as Record<string, unknown>;
  if (typeof asks !== 'boolean') return null;
  return { asks, country: typeof country === 'string' && /^[A-Z]{2}$/.test(country) ? country : null };
}

/** The sheet that the app shows by itself: the question, the notice, or none. */
export function sheetFor({ chosen, asks, told, asked }: Consent): 'question' | 'notice' | null {
  if (chosen || asks === null) return null;
  if (asks) return asked ? null : 'question';
  return told ? null : 'notice';
}

/** After somebody has turned a switch. The other one stays as it was. */
export const choose = (consent: Consent, parts: Partial<Switches>): Consent => ({
  ...consent,
  ...switches(consent),
  ...parts,
  chosen: true,
});

/** The line below "Usage data" in the settings. */
export function phoneSends(consent: Consent): string {
  const { usage, crashes } = switches(consent);
  if (!consent.chosen && consent.asks) return 'Not decided yet';
  if (usage && crashes) return 'Usage data and crash reports';
  return usage ? 'Usage data' : crashes ? 'Crash reports' : 'Off';
}

/** `machine/[id]/cpu`: the route as its files are named, never with what stands in it. */
export const screenName = (segments: readonly string[]): string =>
  segments.filter((segment) => !segment.startsWith('(')).join('/') || 'index';

/** What counts as an action, and under which name. Nothing else is counted. */
export const ACTIONS: Record<string, string> = {
  kill: 'kill',
  restartService: 'restart service',
  setRule: 'change rule',
  switchRule: 'change rule',
  removeRule: 'remove rule',
  setReceiver: 'change receiver',
  removeReceiver: 'remove receiver',
  testReceiver: 'test receiver',
  setRecording: 'change recording',
  pair: 'pair',
  remove: 'remove machine',
};

function listed(of: keyof Switches, field: 'events' | 'properties'): Set<string> {
  const entries = collected.collected.filter(
    (entry) => entry.from.includes('app') && (entry.switch === of || entry.switch === 'both'),
  );
  return new Set(entries.flatMap((entry) => entry[field] ?? []));
}

const EVENTS = { usage: listed('usage', 'events'), crashes: listed('crashes', 'events') };
const PROPERTIES = { usage: listed('usage', 'properties'), crashes: listed('crashes', 'properties') };

/**
 * Takes out of the text of an error what could say something about somebody, rather too much than
 * too little. `names` are those of the paired machines.
 */
export function scrub(text: string, names: readonly string[]): string {
  let clean = text.slice(0, 2000);
  // The longest first, so that no part of a name stays.
  for (const name of [...names].sort((a, b) => b.length - a.length)) {
    if (!name) continue;
    const literal = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    clean = clean.replace(new RegExp(`(?<![\\p{L}\\p{N}])${literal}(?![\\p{L}\\p{N}])`, 'giu'), '<name>');
  }
  return (
    clean
      // All in quotation marks or backticks, also when the end is cut off.
      .replace(/"[^"]*("|$)|`[^`]*(`|$)|“[^”]*(”|$)|„[^“”]*([“”]|$)|«[^»]*(»|$)|‘[^’]*(’|$)/g, '…')
      // An apostrophe within a word opens nothing.
      .replace(/(?<![\p{L}\p{N}])'(?:[^']|'(?=\p{L}))*('|$)/gu, '…')
      .replace(/[a-z][a-z\d+.-]*:\/\/\S*/gi, '<url>')
      .replace(/\S+@\S+/g, '<email>')
      // File paths, also relative ones and those of Windows. Names of files can have spaces, so each
      // goes up to the next colon, or to the end.
      .replace(/\S*[/\\][\s\S]*?(?=: |$)/g, '<path>')
      .replace(/(?<![\w.-])[\w-]+(\.[\w-]+)*\.(local|lan|home|internal|ts\.net)(?![\w-])/gi, '<name>')
      .replace(/\d{1,3}(\.\d{1,3}){3}(:\d+)?/g, '<address>')
      .replace(/(?<![\w:])([\da-f]{0,4}:){2,7}[\da-f]{0,4}(%\w+)?(?![\w:])/gi, '<address>')
      .slice(0, 500)
  );
}

type Frame = Record<string, unknown>;
type Thrown = {
  type?: unknown;
  value?: unknown;
  mechanism?: Record<string, unknown>;
  stacktrace?: { type?: unknown; frames?: Frame[] };
};

/** The errors of an `$exception`, with only what says where in the code they happened. */
const exceptions = (thrown: unknown, names: readonly string[]) =>
  (Array.isArray(thrown) ? (thrown as Thrown[]) : []).map(({ type, value, mechanism, stacktrace }) => ({
    type: scrub(String(type), names),
    // What a machine said can name its processes and services, see `MachineSaid`.
    value: type === 'MachineSaid' ? '' : scrub(String(value), names),
    mechanism: mechanism && { type: mechanism.type, handled: mechanism.handled, synthetic: mechanism.synthetic },
    stacktrace: stacktrace && {
      type: stacktrace.type,
      frames: (stacktrace.frames ?? []).map((frame) => ({
        platform: frame.platform,
        function: frame.function,
        filename: typeof frame.filename === 'string' ? frame.filename.split('/').at(-1) : undefined,
        lineno: frame.lineno,
        colno: frame.colno,
        in_app: frame.in_app,
        chunk_id: frame.chunk_id,
      })),
    },
  }));

type Sent = { event: string; properties?: Record<string, unknown>; $set?: unknown; $set_once?: unknown };

/**
 * For `before_send`: only events and properties that collected.json names for the app get through.
 * `common` is what goes with every event, as far as the switch of the event covers it. Null drops
 * the event.
 */
export function filtered<Event extends Sent>(
  event: Event,
  may: Switches,
  common: Record<string, unknown>,
  names: readonly string[],
): Event | null {
  const of = event.event === '$exception' ? 'crashes' : 'usage';
  if (!may[of] || !EVENTS[of].has(event.event)) return null;
  const all = Object.entries({ ...event.properties, ...common });
  const properties: Record<string, unknown> = Object.fromEntries(all.filter(([name]) => PROPERTIES[of].has(name)));
  if (of === 'crashes') {
    properties.$exception_list = exceptions(event.properties?.$exception_list, names);
    properties.$exception_level = event.properties?.$exception_level;
  }
  // No profile of a person, and no place worked out from the address.
  properties.$process_person_profile = false;
  properties.$geoip_disable = true;
  return { ...event, properties, $set: undefined, $set_once: undefined };
}
