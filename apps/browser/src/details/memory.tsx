// Memory: what it consists of, which programs have it, swap, and the same over time.
import { clean } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { capacity, partOf, share, size } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { appName } from '@pocketop/client/measures.ts';
import { byUse, slices } from '@pocketop/client/programs.ts';
import type { UsageSeries } from '@pocketop/protocol';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { type Line, RecordedGraph } from '../parts/graph.tsx';
import { MemoryHead } from '../parts/heads.tsx';
import { graphOf, layerColors, programsOf } from '../parts/live-data.ts';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Waiting } from '../parts/states.tsx';
import { useWatch } from '../use.ts';
import { Detail, figuresOf, Recorded, Using } from './shared.tsx';

const NEEDS = { memory: true, processes: true };
/** As many as there are colours, without the one of everything else. */
const MOST = 5;

export default function Memory() {
  const { connection, state, online, now } = useScreen();
  useWatch(NEEDS);
  const { live, recent, alerts, tooOldFor } = state;
  const { memory } = live;

  if (!live.time) {
    return (
      <Detail title="Memory">
        <Waiting />
      </Detail>
    );
  }
  const programs = programsOf(live.processes);

  return (
    <Detail
      title="Memory"
      second={memory ? capacity(memory.total) : undefined}
      stage={
        memory ? (
          <>
            <div className="stage">
              <MemoryHead live={live} recent={recent} alerts={alerts} connection={connection} online={online} now={now} />
            </div>
            <LiveGraph name="Memory by program" data={graphOf('memory', live, recent)} />
          </>
        ) : null
      }
    >
      {memory ? (
        <div className="details-two">
          <Section title="What it consists of">
            <Facts
              rows={[
                ['Used', size(memory.used)],
                ['Available', size(Math.max(0, memory.total - memory.used))],
                memory.cache != null && ['Cache', size(memory.cache)],
                memory.free != null && ['Free', size(memory.free)],
                memory.swapTotal > 0 && [
                  'Swap',
                  `${partOf(memory.swapUsed, memory.swapTotal)} (${share(percent(memory.swapUsed, memory.swapTotal))})`,
                ],
              ]}
            />
            {memory.cache != null ? <p className="quiet">The cache is given back when a program needs it.</p> : null}
          </Section>
          <Using
            programs={byUse(programs, 'memory').filter((one) => one.memory > 0)}
            value={(program) => (
              <>
                <span className="quiet">{share(percent(program.memory, memory.total))}</span> <b>{size(program.memory)}</b>
              </>
            )}
            processes={live.processes.length}
          />
        </div>
      ) : null}
      <Recorded<{ names: string[]; apps: UsageSeries[] }>
        metrics={['memory.used_bytes']}
        by="memory"
        also={{
          // The same programs as now, asked again once they have arrived. An older machine only says
          // how much in all.
          key: programs.length > 0 ? 'memory by app' : 'memory',
          ask: async (range, points) => {
            const { live: then } = connection.getState();
            const names = tooOldFor.includes('usageOver')
              ? []
              : [...new Set(slices(programsOf(then.processes), 'memory', MOST, 0).slices.map(({ name }) => appName(name)))];
            const apps = names.length ? await connection.usageOver({ range, by: 'app', names, points }) : [];
            return { names, apps };
          },
        }}
        draw={({ series, events, also }) => {
          const used = series[0]?.points ?? [];
          const total = live.memory?.total ?? 0;
          const inPercent = (bytes: number) => (total ? share(percent(bytes, total)) : size(bytes));
          const found = also.names.map(
            (name) => new Map(also.apps.find((app) => app.name === name)?.points.map((point) => [point.time, point.memory])),
          );
          const lines: Line[] = found.length
            ? [
                ...found.map((app, i) => ({
                  name: also.names[i]!,
                  points: used.map(({ time }) => ({ time, average: app.get(time) ?? 0, peak: app.get(time) ?? 0 })),
                })),
                {
                  name: 'Everything else',
                  points: used.map(({ time, average, peak }) => {
                    const rest = Math.max(0, average - found.reduce((sum, app) => sum + (app.get(time) ?? 0), 0));
                    return { time, average: rest, peak: Math.max(rest, peak - average + rest) };
                  }),
                },
              ]
            : [{ points: used }];
          const colors = layerColors(also.names);
          return {
            figures: figuresOf(used, inPercent),
            main: used,
            above: found.length ? (
              <ul className="details-keys" aria-label="Which colour is which">
                {lines.map((line, i) => (
                  <li key={i}>
                    <i style={{ background: colors[i] }} />
                    {clean(line.name ?? '')}
                  </li>
                ))}
              </ul>
            ) : null,
            graphs: (
              <RecordedGraph
                name="Memory"
                lines={lines}
                kind={found.length ? 'layers' : 'lines'}
                format={inPercent}
                top={total || undefined}
                base={1024}
                gaps={gaps(events, used)}
              />
            ),
          };
        }}
      />
    </Detail>
  );
}
