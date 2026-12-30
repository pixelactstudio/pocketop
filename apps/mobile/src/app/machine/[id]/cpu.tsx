// CPU: now, per thread and by program, and what was recorded.
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { count, plural, share } from '@pocketop/client/format.ts';
import { loadText, processorFacts, processorName, samplesOf, together } from '@pocketop/client/measures.ts';
import { busiestPrograms, byUse, threads } from '@pocketop/client/programs.ts';

import { useMachineState } from '@/machines';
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

const NEEDS = { cpu: true, busiest: true };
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
  return (
    <RecordedSection
      id="cpu"
      by="cpu"
      label="CPU over time"
      load={async ({ range, points }) =>
        (await connection.history({ range, points, metrics: ['cpu.used_percent'] }))[0]?.points ?? []
      }
      draw={(points) => ({
        samples: together([points]),
        top: 100,
        scale: { upper: '100%' },
        value: ({ values }) => share(values[0]!),
        figures: figuresOf(points, share),
      })}
    />
  );
}
