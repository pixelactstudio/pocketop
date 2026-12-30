// How long a service or a container ran in the last 30 days, and what happened to it.
import type { ReactNode } from 'react';
import { View } from 'react-native';
import { gaps, ran, type RunState } from '@pocketop/client/events.ts';
import { date, midnight, plural, shareExactly, span, when } from '@pocketop/client/format.ts';
import { eventWord } from '@pocketop/client/used.ts';

import { ThirtyDays } from './graphs/days.tsx';
import { TwoFigures } from './graphs/frame.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { useNow } from './now.ts';
import { EventRow, SectionTitle } from './rows.tsx';
import { useFrame } from './use-live.ts';
import { Says } from './waiting.tsx';

const DAY = 86_400_000;
/** More than fits on a page, and enough to reach back for one that changes each day. */
const MOST_EVENTS = 4000;
const SHOWN = 8;

/** Every ten days back from now. */
function ticksOf(from: number, to: number) {
  return [
    { time: from, label: date(from), align: 'left' as const },
    ...[20, 10].map((days) => ({ time: midnight(to, -days), label: date(midnight(to, -days)) })),
    { time: to, label: 'Today', align: 'right' as const },
  ];
}

export function Last30Days({
  kind,
  name,
  state,
  instead,
}: {
  kind: 'service' | 'container';
  name: string;
  /** What it does now. */
  state: RunState;
  /** When starts and stops are not recorded: says why, in place of everything. */
  instead?: ReactNode;
}) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const now = useNow();
  const { data, error } = useAnswer(
    instead ? null : `30 days ${kind} ${name} ${Math.floor(now / 300_000)} ${state}`,
    frame.status === 'online',
    async () => {
      const range = { from: Date.now() - 30 * DAY, to: Date.now() };
      return { range, events: await connection.events(range, MOST_EVENTS, [kind, 'agent']) };
    },
  );
  const found = data ? ran(data.events, name, data.range, state, gaps(data.events)) : null;
  const word = kind === 'service' ? 'Failed' : 'Stopped';
  const bad = found ? found[kind === 'service' ? 'failed' : 'stopped'] : null;
  const events = data?.events.filter((event) => event.kind === kind && event.subject === name) ?? [];
  const percent = found?.percent ?? null;

  return (
    <View>
      <SectionTitle title="Last 30 days" />
      {instead ??
        (!data || !found || !bad ? (
          error ? (
            <Says text={error} />
          ) : (
            <View accessible accessibilityLabel="Reading" style={{ height: 140 }} />
          )
        ) : (
          <>
            <TwoFigures
              figures={[
                { name: 'Ran', value: percent === null ? '–' : shareExactly(percent) },
                { name: word, value: plural(bad.times, 'time'), unit: bad.times ? span(bad.ms) : undefined },
              ]}
            />
            <ThirtyDays
              range={data.range}
              parts={found.parts}
              ticks={ticksOf(data.range.from, data.range.to)}
              label={`${percent === null ? 'Nothing recorded' : `Ran ${shareExactly(percent)}`} of the last 30 days, ${word.toLowerCase()} ${plural(bad.times, 'time')}`}
            />
            {events.length === 0 ? <Says text="No events in these days." /> : null}
            {events.slice(0, SHOWN).map((event, index) => {
              const said = eventWord(event.message, name);
              return (
                <EventRow
                  key={`${event.time} ${index}`}
                  severity={said.severity}
                  icon="info"
                  title={said.title}
                  time={when(event.time, now)}
                />
              );
            })}
          </>
        ))}
    </View>
  );
}
