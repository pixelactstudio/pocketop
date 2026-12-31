// The processor: now, per core and by program, and what was recorded.
import { clean } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { cores, heat, plural, power, share } from '@pocketop/client/format.ts';
import { processorFacts, processorName } from '@pocketop/client/measures.ts';
import { busiestPrograms, byUse, threads } from '@pocketop/client/programs.ts';
import { around, isProcessor, processorSensor } from '@pocketop/client/sensors.ts';
import { combine } from '@pocketop/client/series.ts';
import { Link } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { CpuHead } from '../parts/heads.tsx';
import { graphOf } from '../parts/live-data.ts';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Waiting } from '../parts/states.tsx';
import { useScale } from '../prefs.ts';
import { useWatch } from '../use.ts';
import { Detail, figuresOf, Recorded, Using } from './shared.tsx';

const NEEDS = { cpu: true, busiest: true, temperatures: true };

export default function Cpu() {
  const scale = useScale();
  const { machine, connection, state, online, now } = useScreen();
  useWatch(NEEDS);
  const { live, recent, alerts } = state;
  const { cpu } = live;

  if (!live.time) {
    return (
      <Detail title="CPU">
        <Waiting />
      </Detail>
    );
  }
  const { processes, programs } = busiestPrograms(live);
  const groups = cpu ? threads(cpu.cores) : null;
  const hot = processorSensor(live.temperatures);
  const there = { params: { id: machine.id }, className: 'details-link' };
  const facts = !cpu
    ? []
    : [
        ...processorFacts(cpu).map(({ name, value }) => [name, value] as const),
        ...(!hot
          ? []
          : [
              [
                'Temperature',
                <Link to="/machines/$id/heat" {...there}>
                  {heat(hot.celsius, scale)}
                </Link>,
              ] as const,
            ]),
        ...(cpu.watts === null
          ? []
          : [
              [
                'Power',
                <Link to="/machines/$id/power" {...there}>
                  {power(cpu.watts)}
                </Link>,
              ] as const,
            ]),
      ];

  return (
    <Detail
      title="CPU"
      second={cpu ? clean(processorName(cpu.model)) : undefined}
      stage={
        cpu ? (
          <>
            <div className="stage">
              <CpuHead live={live} recent={recent} alerts={alerts} connection={connection} online={online} now={now} />
            </div>
            <LiveGraph name="CPU" data={graphOf('cpu', live, recent)} />
          </>
        ) : null
      }
    >
      {cpu ? (
        <div className="details-two">
          {cpu.cores.length > 0 && groups ? (
            <Section title={plural(cpu.cores.length, 'thread')} aside={<span className="quiet">busiest {share(Math.max(...cpu.cores))}</span>}>
              <Facts
                rows={[
                  ['At the limit, 90% and more', groups.atLimit],
                  ['Busy, 50 to 90%', groups.busy],
                  ['Some work, 10 to 50%', groups.some],
                  ['Idle, below 10%', groups.idle],
                ]}
              />
              <ol className="details-cores" start={0} aria-label="Each thread">
                {cpu.cores.map((core, i) => (
                  <li key={i} className={core < 10 ? 'idle' : undefined}>
                    <span>{i}</span>
                    <b>{share(core)}</b>
                  </li>
                ))}
              </ol>
            </Section>
          ) : null}
          <div className="details-stack">
            {facts.length > 0 ? (
              <Section title="Processor">
                <Facts rows={facts} />
              </Section>
            ) : null}
            <Using
              programs={byUse(programs, 'cpu').filter((one) => one.cpu > 0)}
              value={(program) => <b>{cores(program.cpu)}</b>}
              processes={processes}
            />
          </div>
        </div>
      ) : null}
      <Recorded
        metrics={['cpu.used_percent', 'temperature.celsius']}
        by="cpu"
        draw={({ series, events }) => {
          const points = series.find(({ metric }) => metric === 'cpu.used_percent')?.points ?? [];
          // The hottest one can be another each moment.
          const degrees = combine(series.filter(({ metric, label }) => metric === 'temperature.celsius' && isProcessor(label)), 'max');
          return {
            figures: figuresOf(points, share),
            main: points,
            graphs: (
              <>
                <RecordedGraph name="CPU" lines={[{ points }]} format={share} top={100} gaps={gaps(events, points)} />
                {degrees.length > 0 ? (
                  <RecordedGraph
                    name="Temperature of the processor"
                    title="Temperature"
                    lines={[{ points: degrees }]}
                    format={(value) => heat(value, scale)}
                    {...around(hot?.critical ?? null, degrees.map(({ average }) => average))}
                    height={96}
                    gaps={gaps(events, points)}
                  />
                ) : null}
              </>
            ),
          };
        }}
      />
    </Detail>
  );
}
