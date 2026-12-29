// What the machine recorded, for the graphs.
import type { Event, Metric, Series } from '@pocketop/protocol';

import { useScreen } from '../context.ts';
import { RANGES, type Range } from '../graph.ts';
import { type Asked, useAsk } from '../use.ts';
import type { TimeSpan } from './graph.tsx';

/** `events` are those of the agent, for `gaps(events, points)`. */
export type Recorded = { range: TimeSpan; series: Series[]; events: Event[] };

/** What else to ask for the same time, so that both fit together. `key` names it. */
export type Also<A> = { key: string; ask: (span: TimeSpan, points: number) => Promise<A> };

/** Some metrics over the last hour, day, week, month or year, asked again as it moves; or over a fixed time. */
export function useRecorded<A = undefined>(range: Range | TimeSpan, metrics: Metric[], also?: Also<A>): Asked<Recorded & { also: A }> {
  const { connection } = useScreen();
  const moving = typeof range === 'string' ? RANGES[range] : null;
  const key = `recorded ${typeof range === 'string' ? range : `${range.from}-${range.to}`} ${metrics.join()} ${also?.key ?? ''}`;
  return useAsk(
    key,
    async () => {
      const span = typeof range === 'string' ? { from: Date.now() - RANGES[range].span, to: Date.now() } : range;
      const points = moving?.points ?? 240;
      const [series, events, more] = await Promise.all([
        // Some screens only ask for what `also` asks.
        metrics.length ? connection.history({ range: span, points, metrics }) : [],
        connection.events(span, 500, ['agent']).catch(() => []),
        also?.ask(span, points),
      ]);
      return { range: span, series, events, also: more as A };
    },
    { every: moving?.every ?? 0 },
  );
}
