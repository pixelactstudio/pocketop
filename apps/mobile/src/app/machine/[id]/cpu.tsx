// CPU: now with its temperature and power, per thread and by program, and what was recorded.
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { count, heat, plural, power, share } from '@pocketop/client/format.ts';
import { curve, type Live } from '@pocketop/client/live.ts';
import { loadText, processorFacts, processorName, samplesOf, together } from '@pocketop/client/measures.ts';
import { busiestPrograms, byUse, threads } from '@pocketop/client/programs.ts';
import { isProcessor, nearLimit, processorSensor } from '@pocketop/client/sensors.ts';
import { combine, niceTop } from '@pocketop/client/series.ts';

import { useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { Lane } from '@/ui/graphs/lanes';
import { LastMinute } from '@/ui/last-minute';
import { useEntry } from '@/ui/machine';
import { MachinePage } from '@/ui/page';
import { ProgramRows, useOpenRunning } from '@/ui/program-rows';
import { figuresOf, RecordedSection } from '@/ui/recorded-section';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, SmallFigure, Threads } from '@/ui/stage';
import { useFrame, useWatch } from '@/ui/use-live';
import { Waiting } from '@/ui/waiting';

const NEEDS = { cpu: true, busiest: true, temperatures: true };
const LOADS = ['Load, 1 min', '5 min', '15 min'];

export default function Cpu() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title="CPU" state={frame} live>
      {frame.live.time === 0 ? (
        <Waiting state={frame} />
      ) : (
        <Now />
      )}
    </MachinePage>
  );
}

function Now() {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const { scale } = useSettings();
  const all = useOpenRunning();
  const { cpu } = state.live;
  // Nothing to draw, but what was recorded is there.
  if (!cpu) {
    return (
      <Sheet>
        <Recorded />
      </Sheet>
    );
  }
  const old = state.status !== 'online';
  const { processes, programs } = busiestPrograms(state.live);
  const facts = processorFacts(cpu);
  const sensor = processorSensor(state.live.temperatures);
  const last = state.live.time;
  const range = { from: last - 60_000, to: last };
  const line = (need: 'cpu' | 'temperatures', value: (live: Live) => number | null | undefined) => curve(state.recent, need, value);
  const watts = line('cpu', (live) => live.cpu?.watts);
  return (
    <>
      <Groups>
        <View>
          <Headline value={share(cpu.usage)} below={clean(processorName(cpu.model))} lines={2} old={old}>
            {cpu.load?.map((load, index) => <SmallFigure key={index} value={loadText(load)} label={LOADS[index]!} />)}
          </Headline>
          <LastMinute
            state={state}
            what="CPU"
            format={share}
            samples={samplesOf(state.recent, 'cpu', (live) => (live.cpu ? [live.cpu.usage] : null))}
            top={100}
            scale={{ upper: '100%', middle: '50%' }}
          />
        </View>
        {sensor || cpu.watts !== null ? (
          <View>
            {sensor ? (
              <Lane
                range={range}
                sign={old ? undefined : nearLimit(sensor.celsius, sensor.critical)}
                lane={{
                  name: 'Temperature',
                  points: line('temperatures', (live) => processorSensor(live.temperatures)?.celsius),
                  top: sensor.critical ?? 100,
                  value: () => [heat(sensor.celsius, scale), sensor.critical === null ? undefined : `of ${heat(sensor.critical, scale)}`],
                }}
              />
            ) : null}
            {cpu.watts === null ? null : (
              <Lane
                range={range}
                lane={{
                  name: 'Power',
                  points: watts,
                  top: niceTop(Math.max(1, ...watts.map(({ value }) => value)), 10),
                  value: () => [power(cpu.watts!)],
                }}
              />
            )}
          </View>
        ) : null}
      </Groups>
      <Sheet>
        {cpu.cores.length > 0 || facts.length > 0 ? (
          <View>
            {cpu.cores.length > 0 ? (
              <>
                <SectionTitle
                  title={plural(cpu.cores.length, 'thread')}
                  note={`busiest ${share(Math.max(...cpu.cores))}`}
                />
                <Threads {...threads(cpu.cores)} />
              </>
            ) : null}
            {facts.map((fact) => (
              <FactRow key={fact.name} {...fact} />
            ))}
          </View>
        ) : null}
        {programs.length > 0 ? (
          <View>
            <SectionTitle title="Using it now" link={{ label: `All ${count(processes)}`, onPress: all }} />
            <ProgramRows programs={byUse(programs, 'cpu').slice(0, 4)} old={old} />
          </View>
        ) : null}
        <Recorded />
      </Sheet>
    </>
  );
}

function Recorded() {
  const { connection } = useEntry();
  const { scale } = useSettings();
  return (
    <RecordedSection
      id="cpu"
      by="cpu"
      label="CPU over time"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['cpu.used_percent', 'temperature.celsius'] });
        const hot = combine(all.filter(({ metric, label }) => metric === 'temperature.celsius' && isProcessor(label ?? '')), 'max');
        return {
          used: all.find(({ metric }) => metric === 'cpu.used_percent')?.points ?? [],
          hot: new Map(hot.map(({ time, average }) => [time, average])),
        };
      }}
      draw={({ used, hot }) => ({
        samples: together([used]),
        top: 100,
        scale: { upper: '100%' },
        value: ({ time, values }) => {
          const celsius = hot.get(time);
          return celsius === undefined ? share(values[0]!) : `${share(values[0]!)}, ${heat(celsius, scale)}`;
        },
        figures: figuresOf(used, share),
      })}
    />
  );
}
