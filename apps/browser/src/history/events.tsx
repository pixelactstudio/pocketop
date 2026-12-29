// What happened on a machine: when, each thing by day, and what happened more than once.
import { cleanText } from '@pocketop/client/check.ts';
import { EVENT_FILTERS, type EventFilter, isOfFilter } from '@pocketop/client/events.ts';
import { clock, count, day, midnight, plural, when } from '@pocketop/client/format.ts';
import type { Event, TimeRange } from '@pocketop/protocol';
import { useNavigate } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import type { Range } from '../graph.ts';
import { Icon } from '../parts.tsx';
import { Chips, SearchField } from '../parts/controls.tsx';
import { Band, RecordedGraph } from '../parts/graph.tsx';
import { PageHead, Section } from '../parts/page.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Answer, Nothing } from '../parts/states.tsx';
import { useAsk } from '../use.ts';
import { again, perStep } from './logic.ts';
import { EventRow, EventSign, MOST_EVENTS, spanOf, TimeBar, useLook } from './shared.tsx';
import './history.css';

const SHOWN: Range[] = ['1h', '24h', '7d', '30d', '1y'];
const HOUR = 3_600_000;
const DAY = 24 * HOUR;
/** How long one bar of the graph is. */
const STEP: Record<Range, number> = { '1h': HOUR / 12, '24h': HOUR, '7d': 6 * HOUR, '30d': DAY, '1y': 7 * DAY };
/** Rows drawn at first, and with each "Show more". */
const PAGE = 100;
/** Groups of what happened more than once, and times of each. */
const GROUPS = 30;

const WORDS: Partial<Record<EventFilter, string>> = { Phones: 'Devices' };

export default function Events() {
  const { machine, connection, now } = useScreen();
  const { range, end, show, find = '', set } = useLook(SHOWN, '7d');
  const filter = EVENT_FILTERS.find((one) => one === show) ?? 'All';
  const [limit, setLimit] = useState(PAGE);
  const navigate = useNavigate();
  const events = useAsk(
    `events page ${range} ${end ?? 'now'}`,
    async () => {
      const span = spanOf(range, end);
      return { range: span, events: await connection.events(span, MOST_EVENTS) };
    },
    { every: end === null ? 60_000 : 0 },
  );

  return (
    <div className="sheet page">
      <PageHead title="Events" />
      <TimeBar ranges={SHOWN} range={range} end={end} onChange={set} />
      <Answer of={events}>
        {({ range: asked, events: all }) => {
          const wanted = find.trim().toLowerCase();
          const found = all.filter(
            (event) =>
              isOfFilter(filter, event) && (!wanted || `${event.message} ${event.subject} ${event.about ?? ''}`.toLowerCase().includes(wanted)),
          );
          const counts = new Map(EVENT_FILTERS.map((one) => [one, all.filter((event) => isOfFilter(one, event)).length]));
          const options = Object.fromEntries(
            EVENT_FILTERS.filter((one) => one === 'All' || one === filter || counts.get(one)! > 0).map((one) => [
              one,
              `${WORDS[one] ?? one} ${count(counts.get(one)!)}`,
            ]),
          ) as Record<EventFilter, string>;
          // Before the oldest event of a cut list, nothing is known, which is not the same as nothing.
          const isCut = all.length >= MOST_EVENTS;
          const shownFrom: TimeRange = isCut ? { from: all.at(-1)!.time, to: asked.to } : asked;
          const points = perStep(found, shownFrom, STEP[range]);
          const groups = again(found);
          return (
            <>
              <div className="history-filters">
                <Chips label="Which events" options={options} value={filter} onChange={(next) => (setLimit(PAGE), set({ show: next }))} />
                <SearchField label="Find in events" value={find} onChange={(next) => (setLimit(PAGE), set({ find: next || undefined }))} />
              </div>
              {isCut ? (
                <p className="quiet history-note">Only the newest {count(MOST_EVENTS)} events are shown. Choose a shorter time for older ones.</p>
              ) : null}
              {found.length > 0 ? (
                <RecordedGraph
                  name="How many events"
                  kind="bars"
                  lasting={STEP[range]}
                  range={{ from: points[0]!.time, to: shownFrom.to }}
                  lines={[{ points }]}
                  format={(value) => plural(Math.round(value), 'event')}
                  height={100}
                  onPick={(time) => void navigate({ to: '/machines/$id/history/at/$time', params: { id: machine.id, time: String(Math.round(time)) } })}
                />
              ) : null}
              <div className="history-two">
                <Section title={plural(found.length, 'event')}>
                  {found.length === 0 ? (
                    <Nothing>{all.length === 0 ? 'Nothing happened in this time.' : 'Nothing like this happened.'}</Nothing>
                  ) : (
                    <Days events={found.slice(0, limit)} now={now} />
                  )}
                  {found.length > limit ? (
                    <button type="button" className="button more" onClick={() => setLimit(limit + PAGE)}>
                      Show more
                    </button>
                  ) : null}
                </Section>
                <Section title="Happened again">
                  {groups.length === 0 ? (
                    <Nothing>Nothing happened twice.</Nothing>
                  ) : (
                    <ul className="items">
                      {groups.slice(0, GROUPS).map((group) => (
                        <li key={`${group[0].kind} ${group[0].subject} ${group[0].message}`}>
                          <Again group={group} range={shownFrom} />
                        </li>
                      ))}
                    </ul>
                  )}
                </Section>
              </div>
            </>
          );
        }}
      </Answer>
    </div>
  );
}

/** The events below the day that they are on, the newest first. */
function Days({ events, now }: { events: Event[]; now: number }) {
  const days: [number, Event[]][] = [];
  for (const event of events) {
    const start = midnight(event.time);
    if (days.at(-1)?.[0] !== start) days.push([start, []]);
    days.at(-1)![1].push(event);
  }
  return days.map(([start, of]) => (
    <div key={start}>
      <h3 className="history-day quiet">{start === midnight(now) ? 'Today' : day(start)}</h3>
      <ul className="items">
        {of.map((event, i) => (
          <li key={`${event.time} ${i}`}>
            <EventRow event={event} time={clock(event.time)} />
          </li>
        ))}
      </ul>
    </div>
  ));
}

/** One thing that happened more than once: how often, when last and first, and each time. */
function Again({ group, range }: { group: [Event, ...Event[]]; range: TimeRange }) {
  const { machine, now } = useScreen();
  const [open, setOpen] = useState(false);
  const last = group[0];
  const first = group.at(-1)!;
  const severity = group.some((event) => event.severity === 'critical')
    ? 'critical'
    : group.some((event) => event.severity === 'warning')
      ? 'warning'
      : 'info';
  const times = [...new Set(group.map((event) => event.time))];
  // A moment is too short to be seen, so each has a width.
  const wide = (range.to - range.from) / 300;
  const often = `${count(group.length)} times`;
  return (
    <details className="history-again" onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="item">
        <EventSign event={{ ...last, severity }} />
        <span className="words">
          <span className="title">{cleanText(last.message, 200)}</span>
          <span className="second">
            {often}, last {when(last.time, now)}
          </span>
        </span>
        <Icon name={open ? 'fold' : 'unfold'} size={16} className="history-fold" />
      </summary>
      {open ? (
        <>
          <p className="quiet history-note">First {when(first.time, now)}</p>
          <Band
            range={range}
            label={`${often} from ${when(first.time, now)} to ${when(last.time, now)}`}
            bad={severity === 'warning' ? 'warning' : 'critical'}
            parts={times.reverse().map((time) => ({ from: time, to: time + wide, state: severity === 'info' ? 'running' : 'failed' }))}
          />
          <ul className="items history-times">
            {group.slice(0, GROUPS).map((event, i) => (
              <li key={`${event.time} ${i}`}>
                <LinkItem
                  to="/machines/$id/history/at/$time"
                  params={{ id: machine.id, time: String(Math.round(event.time)) }}
                  name={when(event.time, now)}
                  second={event.message === last.message ? undefined : cleanText(event.message, 200)}
                />
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </details>
  );
}
