// What more than one page of the history draws: the time that is shown, events, and the highest
// values with who caused them.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { dates, share, when } from '@pocketop/client/format.ts';
import { topTotals } from '@pocketop/client/measures.ts';
import { EVENT_ICONS } from '@pocketop/client/past.ts';
import type { Event, TimeRange } from '@pocketop/protocol';
import { Link, useNavigate, useSearch } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { RANGES, type Range, timeWords } from '../graph.ts';
import { Icon } from '../parts.tsx';
import { Ranges } from '../parts/controls.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Nothing } from '../parts/states.tsx';
import type { Look } from '../routes.tsx';
import { useAsk } from '../use.ts';
import { leadsTo, type Peak, stepped } from './logic.ts';

/** The agent gives no more events at once. */
export const MOST_EVENTS = 1000;

/** What the graphs of each machine showed last, for the way back from one of its moments. */
export const lastLook = new Map<string, Look>();

/** The range and the end that are shown, from the address, and how to change them. */
export function useLook(ranges: Range[], fallback: Range) {
  const search: Look = useSearch({ strict: false });
  const navigate = useNavigate();
  const range = ranges.find((one) => one === search.range) ?? fallback;
  // An end that is not in the past is now.
  const end = search.end && search.end < Date.now() ? search.end : null;
  const set = (patch: Look) =>
    void navigate({ to: '.', search: (before: Look) => ({ ...before, ...patch }) as never, replace: true, resetScroll: false });
  return { ...search, range, end, set };
}

/** From when to when a range is, as it is now or as it ended. */
export const spanOf = (range: Range, end: number | null): TimeRange => {
  const to = end ?? Date.now();
  return { from: to - RANGES[range].span, to };
};

/** The words of a stretch of time, such as "Last 24 hours" or "16 to 23 Dec". */
export function spanWords(range: Range, end: number | null, now: number): string {
  if (end === null) return `The ${RANGES[range].words}`;
  const { from, to } = spanOf(range, end);
  return RANGES[range].span <= 86_400_000 ? `${when(from, now)} to ${when(to, now)}` : dates(from, to);
}

/** The ranges, and one stretch earlier or later. */
export function TimeBar({
  ranges,
  range,
  end,
  oldest = null,
  onChange,
}: {
  ranges: Range[];
  range: Range;
  end: number | null;
  /** The start of the oldest record. Nothing is before it. */
  oldest?: number | null;
  onChange: (patch: Look) => void;
}) {
  const { now } = useScreen();
  const step = (by: 1 | -1) => onChange({ end: stepped(end, by, RANGES[range].span, Date.now()) ?? undefined });
  return (
    <div className="history-bar">
      <Ranges value={range} ranges={ranges} onChange={(next) => onChange({ range: next, end: undefined })} />
      <div className="history-step">
        <button
          type="button"
          className="icon-button"
          aria-label="Earlier"
          title="Earlier"
          disabled={oldest !== null && spanOf(range, end).from <= oldest}
          onClick={() => step(-1)}
        >
          <Icon name="earlier" />
        </button>
        <span className="quiet" aria-live="polite">
          {spanWords(range, end, now)}
        </span>
        <button type="button" className="icon-button" aria-label="Later" title="Later" disabled={end === null} onClick={() => step(1)}>
          <Icon name="next" />
        </button>
      </div>
    </div>
  );
}

/** The sign of an event: what it is about, or in amber or red that it is a warning. */
export const EventSign = ({ event: { kind, severity } }: { event: Event }) => (
  <span className={`circle history-sign ${severity}`}>
    <Icon name={severity === 'info' ? (EVENT_ICONS[kind] ?? 'info') : severity} />
    {severity === 'info' ? null : <span className="sr">{severity}: </span>}
  </span>
);

/** An event: a click shows the machine at that moment, the arrow what it is about. */
export function EventRow({ event, time, isBelow = false }: { event: Event; time: string; /** The time, where little room is beside the words. */ isBelow?: boolean }) {
  const { machine } = useScreen();
  const { id } = machine;
  const thing = leadsTo(event);
  const name = thing ? clean(thing.name) : '';
  const label = thing?.page === 'alert' ? 'Open the alert' : `Open ${name}`;
  const onward = { className: 'icon-button onward', title: label, 'aria-label': label };
  return (
    <div className="history-event">
      <LinkItem
        to="/machines/$id/history/at/$time"
        params={{ id, time: String(Math.round(event.time)) }}
        mark={<EventSign event={event} />}
        name={cleanText(event.message, 300)}
        second={isBelow ? time : undefined}
        value={isBelow ? undefined : <span className="quiet">{time}</span>}
      />
      {thing?.page === 'alert' ? (
        <Link to="/machines/$id/alerts" params={{ id }} search={{ rule: thing.name, subject: thing.subject || undefined, since: thing.since }} {...onward}>
          <Icon name="next" size={16} />
        </Link>
      ) : thing?.page === 'service' ? (
        <Link to="/machines/$id/running/service/$name" params={{ id, name: thing.name }} {...onward}>
          <Icon name="next" size={16} />
        </Link>
      ) : thing?.page === 'container' ? (
        <Link to="/machines/$id/running/container/$name" params={{ id, name: thing.name }} {...onward}>
          <Icon name="next" size={16} />
        </Link>
      ) : thing ? (
        <Link to="/machines/$id/running/ports" params={{ id }} {...onward} title="Open the ports" aria-label="Open the ports">
          <Icon name="next" size={16} />
        </Link>
      ) : (
        // Keeps the times of all rows below each other.
        <span className="onward" />
      )}
    </div>
  );
}

/**
 * The highest values of a stretch of time, and which program used the most then. `step` is how long
 * one point of the curves is.
 */
export function Peaks({ peaks, range, step }: { peaks: Peak[]; range: TimeRange; step: number }) {
  const { machine, connection } = useScreen();
  const who = useAsk(`who ${step} ${peaks.map((peak) => `${peak.name} ${peak.time}`).join()}`, () =>
    Promise.all(
      peaks.map(({ time, by }) =>
        by
          ? connection.usage({ from: time, to: time + step }).then(
              (totals) => topTotals(totals, by, 1)[0],
              () => undefined,
            )
          : undefined,
      ),
    ),
  );
  if (peaks.length === 0) return <Nothing>Nothing was recorded in this time.</Nothing>;
  return (
    <ul className="items">
      {peaks.map((peak, i) => (
        <li key={peak.name}>
          <LinkItem
            to="/machines/$id/history/at/$time"
            params={{ id: machine.id, time: String(Math.round(peak.time)) }}
            icon={peak.icon}
            name={peak.name}
            second={[timeWords(peak.time, range.to - range.from), who.data?.[i] && clean(who.data[i]!)].filter(Boolean).join(', ')}
            value={<b>{peak.value}</b>}
          />
        </li>
      ))}
    </ul>
  );
}

export const percentOf = (part: number, all: number): string => share((part / all) * 100);
