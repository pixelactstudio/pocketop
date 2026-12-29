// What the machine recorded, for the graphs.
import type { Event, Metric, Series } from '@pocketop/protocol';

import { useScreen } from '../context.ts';
import { RANGES, type Range } from '../graph.ts';
import { type Asked, useAsk } from '../use.ts';
import type { TimeSpan } from './graph.tsx';

/** `events` are those of the agent, for `gaps(events, points)`. */
export type Recorded = { range: TimeSpan; series: Series[]; events: Event[] };

/** Some metrics over the last hour, day, week, month or year, asked again as it moves; or over a fixed time. */
export function useRecorded(range: Range | TimeSpan, metrics: Metric[]): Asked<Recorded> {
  const { connection } = useScreen();
  const moving = typeof range === 'string' ? RANGES[range] : null;
  const key = `recorded ${typeof range === 'string' ? range : `${range.from}-${range.to}`} ${metrics.join()}`;
  return useAsk(
    key,
    async () => {
      const span = typeof range === 'string' ? { from: Date.now() - RANGES[range].span, to: Date.now() } : range;
      const [series, events] = await Promise.all([
        connection.history({ range: span, points: moving?.points ?? 240, metrics }),
        connection.events(span, 500, ['agent']).catch(() => []),
      ]);
      return { range: span, series, events };
    },
    { every: moving?.every ?? 0 },
  );
}
