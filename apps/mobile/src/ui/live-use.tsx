// The last minute of what one process, service or container uses, by the chosen measure.
import type { State } from '@pocketop/client/connection.ts';
import { cores, size, speed } from '@pocketop/client/format.ts';
import { curve, type Live } from '@pocketop/client/live.ts';
import type { Measure } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';
import { coresTop, topName } from '@pocketop/client/used.ts';

import { LastMinute } from './last-minute.tsx';

export const LABELS: Record<Measure, string> = { cpu: 'CPU', memory: 'Memory', disk: 'Disk', network: 'Network' };

export function LiveUse({
  state,
  measure,
  value,
}: {
  state: State;
  measure: Measure;
  /** Percent of one core, bytes or bytes per second. Null when it cannot be said. */
  value: (live: Live) => number | null;
}) {
  const samples = curve(state.recent, 'processes', value).map((dot) => ({ time: dot.time, values: [dot.value] }));
  const most = Math.max(0, ...samples.map(({ values }) => values[0]!));
  const top = measure === 'cpu' ? coresTop(most) * 100 : niceTop(Math.max(measure === 'memory' ? 1024 ** 2 : 1024, most), 1024);
  const text = measure === 'cpu' ? cores : measure === 'memory' ? size : speed;
  return (
    <LastMinute
      state={state}
      what={LABELS[measure]}
      format={text}
      samples={samples}
      top={top}
      scale={
        measure === 'cpu'
          ? { upper: topName(coresTop(most)), middle: String(coresTop(most) / 2) }
          : { upper: text(top), middle: text(top / 2) }
      }
    />
  );
}
