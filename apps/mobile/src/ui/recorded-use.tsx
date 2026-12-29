// "Recorded" for an app, a service or a container: what it used over time.
import type { GroupBy, UsagePoint } from '@pocketop/protocol';
import { capacity, cores, size, speed } from '@pocketop/client/format.ts';
import type { Measure } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';
import { coresTop, topName, usedAt, usedOver } from '@pocketop/client/used.ts';

import { useEntry } from './machine.tsx';
import { RecordedSection, type Drawing } from './recorded-section.tsx';

const TEXT: Record<Measure, (value: number) => string> = { cpu: cores, memory: size, disk: speed, network: speed };

/** The graph of one measure of the steps of a record. */
export function drawUse(points: UsagePoint[], measure: Measure): Drawing {
  const text = TEXT[measure];
  const found = usedOver(points, measure);
  const peak = found?.peak ?? 0;
  const top = measure === 'cpu' ? coresTop(peak) * 100 : niceTop(Math.max(measure === 'memory' ? 1024 ** 2 : 1024, peak), 1024);
  const upper = measure === 'cpu' ? topName(coresTop(peak)) : measure === 'memory' ? capacity(top) : speed(top);
  return {
    samples: points.map((point) => ({ time: point.time, values: [usedAt(point, measure)] })),
    top,
    scale: { upper, middle: measure === 'cpu' ? String(coresTop(peak) / 2) : undefined },
    value: ({ values }) => text(values[0]!),
    figures: found ? [{ name: 'Average', value: text(found.average) }, { name: 'Peak', value: text(found.peak) }] : undefined,
  };
}

export function RecordedUse({
  by,
  name,
  measure,
  title,
}: {
  by: Exclude<GroupBy, 'remote' | 'user'>;
  /** As the machine records it. */
  name: string;
  measure: Measure;
  title?: string;
}) {
  const { connection } = useEntry();
  return (
    <RecordedSection
      id={`use ${by} ${name}`}
      by={measure}
      title={title}
      label="What it used over time"
      load={async ({ range, points }) => (await connection.usageOver({ range, by, names: [name], points }))[0]?.points ?? []}
      draw={(points) => drawUse(points, measure)}
    />
  );
}
