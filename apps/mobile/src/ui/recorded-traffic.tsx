// What was received and sent over time, on the pages of the network and of one interface.
import { speed, speedParts } from '@pocketop/client/format.ts';
import { together } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { combine, niceTop } from '@pocketop/client/series.ts';
import { useEntry } from './machine.tsx';
import { RecordedSection } from './recorded-section.tsx';

/** Of one interface, or of those that are added up, as the machine says now which those are. */
export function RecordedTraffic({ name }: { name?: string }) {
  const { connection } = useEntry();
  return (
    <RecordedSection
      id={name === undefined ? 'network' : `interface ${name}`}
      by="network"
      label="Download and upload over time"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['network.down_rate', 'network.up_rate'] });
        const physical = new Set(connection.state.live.networks.filter((one) => one.physical).map((one) => one.name));
        const own = all.filter(({ label }) => (name === undefined ? physical.size === 0 || physical.has(label) : label === name));
        const of = (metric: string) => combine(own.filter((series) => series.metric === metric), 'sum');
        return { down: of('network.down_rate'), up: of('network.up_rate') };
      }}
      draw={({ down, up }) => {
        const [received, sent] = [summary(down), summary(up)];
        const top = niceTop(Math.max(1024, received?.peak ?? 0, sent?.peak ?? 0), 1024);
        const figure = (title: string, first: number, second: number) => {
          const { number, unit } = speedParts(first);
          return { name: title, value: number, unit: `${unit} down`, second: { value: speed(second), unit: 'up' } };
        };
        return {
          samples: together([down, up]),
          top,
          scale: { upper: speed(top) },
          value: ({ values: [first, second] }) =>
            (first ?? 0) >= (second ?? 0) ? `${speed(first ?? 0)} down` : `${speed(second!)} up`,
          figures:
            received && sent
              ? [figure('Average', received.average, sent.average), figure('Peak', received.peak, sent.peak)]
              : undefined,
        };
      }}
    />
  );
}
