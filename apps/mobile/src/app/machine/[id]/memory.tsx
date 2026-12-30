// Memory: how much, which programs have it, swap, and the same over time.
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { capacity, count, partOf, share, size, sizeParts } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { appName, memoryParts, samplesOf, together } from '@pocketop/client/measures.ts';
import { busiestPrograms, slices } from '@pocketop/client/programs.ts';

import { useMachineState } from '@/machines';
import { LastMinute } from '@/ui/last-minute';
import { useEntry } from '@/ui/machine';
import { MachinePage } from '@/ui/page';
import { useOpenProgram, useOpenRunning } from '@/ui/program-rows';
import { figuresOf, RecordedSection } from '@/ui/recorded-section';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, SmallFigure } from '@/ui/stage';
import { LAYERS } from '@/ui/theme';
import { useFrame, useWatch } from '@/ui/use-live';
import { BarRow, ShareRow } from '@/ui/values';
import { Waiting } from '@/ui/waiting';

const NEEDS = { memory: true, busiest: true };
/** As many as there are colours, without the one of everything else. */
const MOST = 5;

export default function Memory() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title="Memory" state={frame} live>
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
  const all = useOpenRunning();
  const open = useOpenProgram();
  const { memory } = state.live;
  // Nothing to draw, but what was recorded is there.
  if (!memory) {
    return (
      <Sheet>
        <Recorded />
      </Sheet>
    );
  }
  const { processes, programs } = busiestPrograms(state.live);
  const { slices: largest, others } = slices(programs, 'memory', MOST, memory.used);
  const insideOf = (name: string) => {
    const one = programs.find((program) => program.name === name);
    return one?.container ?? one?.service;
  };
  const names = largest.map(({ name }) => name);
  const used = sizeParts(memory.used);
  // The rest can be more than any one program, and then its bar is the whole one.
  const most = Math.max(largest[0]?.memory ?? 0, others) || 1;
  return (
    <>
      <Groups>
        <View>
          <Headline
            value={used.number}
            unit={used.unit}
            below={`${share(percent(memory.used, memory.total))} of ${capacity(memory.total)}`}
            old={state.status !== 'online'}
          >
            <SmallFigure value={size(Math.max(0, memory.total - memory.used))} label="available" />
          </Headline>
          <LastMinute
            state={state}
            what="Memory by program"
            format={size}
            layers
            tall
            samples={samplesOf(state.recent, 'busiest', (live) =>
              live.memory ? memoryParts(busiestPrograms(live).programs, names, live.memory.used) : null,
            )}
            top={memory.total}
            scale={{ upper: capacity(memory.total) }}
          />
        </View>
      </Groups>
      <Sheet>
        {largest.length > 0 ? (
          <View>
            <SectionTitle title="Using it now" link={{ label: `All ${count(processes)}`, onPress: all }} />
            {largest.map((program, index) => (
              <ShareRow
                key={program.name}
                name={program.name}
                inside={insideOf(program.name)}
                title={clean(program.name)}
                part={share(percent(program.memory, memory.total))}
                value={size(program.memory)}
                share={program.memory / most}
                color={LAYERS[index]}
                onPress={() => open(program.name)}
              />
            ))}
            <ShareRow
              name="+"
              title="Everything else"
              part={share(percent(others, memory.total))}
              value={size(others)}
              share={others / most}
              color="layerRest"
            />
          </View>
        ) : null}
        {memory.cache != null || memory.free != null || memory.swapTotal > 0 ? (
          <View>
            {memory.cache != null ? (
              <FactRow name="Cache" second="Given back when a program needs it" value={size(memory.cache)} />
            ) : null}
            {memory.free != null ? <FactRow name="Free" value={size(memory.free)} /> : null}
            {memory.swapTotal > 0 ? (
              <BarRow
                title="Swap"
                value={share(percent(memory.swapUsed, memory.swapTotal))}
                beside={partOf(memory.swapUsed, memory.swapTotal)}
                share={memory.swapUsed / memory.swapTotal}
              />
            ) : null}
          </View>
        ) : null}
        <Recorded />
      </Sheet>
    </>
  );
}

/** By program over time, the same five as now. An older machine only says how much in all. */
function Recorded() {
  const { connection } = useEntry();
  return (
    <RecordedSection
      id="memory"
      by="memory"
      label="Memory over time"
      load={async ({ range, points }) => {
        const { memory } = connection.state.live;
        const top = busiestPrograms(connection.state.live).programs;
        const names = connection.state.tooOldFor.includes('usageOver')
          ? []
          : [...new Set(slices(top, 'memory', MOST, 0).slices.map(({ name }) => appName(name)))];
        const [history, apps] = await Promise.all([
          connection.history({ range, points, metrics: ['memory.used_bytes'] }),
          names.length > 0 ? connection.usageOver({ range, by: 'app', names, points }) : [],
        ]);
        return { total: memory?.total ?? 1, used: history[0]?.points ?? [], names, apps };
      }}
      draw={({ total, used, names, apps }) => {
        const found = names.map(
          (name) => new Map(apps.find((app) => app.name === name)?.points.map((point) => [point.time, point.memory])),
        );
        const samples = found.length
          ? used.map(({ time, average }) => {
              const parts = found.map((app) => app.get(time) ?? 0);
              const rest = Math.max(0, average - parts.reduce((sum, part) => sum + part, 0));
              return { time, values: [...parts, rest] };
            })
          : together([used]);
        const inPercent = (bytes: number) => share(percent(bytes, total));
        return {
          samples,
          kind: found.length ? ('layers' as const) : ('lines' as const),
          top: total,
          scale: { upper: capacity(total) },
          value: ({ values }) => inPercent(values.reduce<number>((sum, value) => sum + (value ?? 0), 0)),
          figures: figuresOf(used, inPercent),
        };
      }}
    />
  );
}
