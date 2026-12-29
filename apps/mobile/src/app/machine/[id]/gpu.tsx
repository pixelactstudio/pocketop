// The graphics card: its use, heat and power now, its memory by program, and what was recorded.
import { useState, type ReactNode } from 'react';
import { ToastAndroid, View } from 'react-native';
import type { Gpu } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';
import { heat, partOf, power, share, size } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { holes, samplesOf, together } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { gpuName, shownGpu } from '@/lib/gpus';
import { pinGpu, useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { Chips, IconButton } from '@/ui/button';
import { Stage } from '@/ui/fold';
import { Lane } from '@/ui/graphs/lanes';
import { LastMinute } from '@/ui/last-minute';
import { useEntry } from '@/ui/machine';
import { StateWord } from '@/ui/notifications';
import { MachinePage } from '@/ui/page';
import { useOpenProgram } from '@/ui/program-rows';
import { RecordedSection } from '@/ui/recorded-section';
import { SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline } from '@/ui/stage';
import { LAYERS } from '@/ui/theme';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { PartsBar, ShareRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { gpus: true, temperatures: true };
/** Sensors that are about a graphics card, to know its limit. */
const SENSOR = /graphics|gpu|radeon|nvidia|nouveau|junction/i;

export default function GraphicsCard() {
  const { machine, connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  const pick = ({ live }: State) => shownGpu(live.gpus, machine.gpu);
  // The one of the overview at first. It stays when another card wakes up meanwhile.
  const [picked, setChosen] = useState(() => (connection.state.live.gpus.length ? pick(connection.state) : null));
  const onOverview = usePick(connection, pick);
  const pinned = usePick(connection, ({ live }) => live.gpus.findIndex(({ name }) => name === machine.gpu));
  const chosen = picked ?? onOverview;
  // As one text, so that the page only renders again when a card comes or goes.
  const names = usePick(connection, ({ live }) => live.gpus.map((gpu) => gpuName(clean(gpu.name))).join('\n'));
  const cards = names ? names.split('\n') : [];
  // Two cards of one kind need a number to be told apart.
  const labels = cards.map((name, i) => (cards.indexOf(name) === cards.lastIndexOf(name) ? name : `${name} ${i + 1}`));
  const pin = () => {
    const card = connection.state.live.gpus[chosen];
    if (!card) return;
    const on = chosen !== pinned;
    pinGpu(machine.fingerprint, on ? card.name : null);
    // This page stays on the card, also when the overview then shows another one.
    setChosen(chosen);
    const text = on ? `${labels[chosen]} stays on the overview` : 'The overview shows the first card that is awake';
    ToastAndroid.show(text, ToastAndroid.SHORT);
  };
  return (
    <MachinePage
      title="Graphics card"
      state={frame}
      live
      actions={
        cards.length > 1 ? (
          <IconButton
            icon="keep"
            label={chosen === pinned ? 'Unpin from the overview' : 'Pin to the overview'}
            chosen={chosen === pinned}
            onPress={pin}
          />
        ) : undefined
      }
    >
      {frame.live.time === 0 ? (
        <Waiting state={frame} />
      ) : cards.length === 0 ? (
        <Says text="This machine shows no graphics card." />
      ) : (
        <Now
          index={chosen}
          cards={
            cards.length > 1 ? (
              <Chips
                label="Graphics card"
                options={labels}
                marks={{ [labels[onOverview]!]: { icon: pinned < 0 ? 'overview' : 'keep', label: 'on the overview' } }}
                value={labels[chosen] ?? labels[0]!}
                onChange={(label) => setChosen(labels.indexOf(label))}
                top={8}
                bottom={8}
              />
            ) : null
          }
        />
      )}
    </MachinePage>
  );
}

function Now({ index, cards }: { index: number; /** The cards to choose from, when there are several. */ cards: ReactNode }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const { scale } = useSettings();
  const open = useOpenProgram();
  const gpu: Gpu | undefined = state.live.gpus[index] ?? state.live.gpus[0];
  if (!gpu) return null;
  const old = state.status !== 'online';
  if (gpu.asleep) {
    return (
      <>
        <Stage>
          {cards}
          <StateWord state="asleep" word="Asleep" second={`${clean(gpu.name)}. Reading it would wake it.`} />
        </Stage>
        <Sheet>
          <Recorded index={index} />
        </Sheet>
      </>
    );
  }
  const own = samplesOf(state.recent, 'gpus', (live) => {
    const found = live.gpus.find((one) => one.name === gpu.name);
    return found ? [found.usage, found.celsius, found.watts] : null;
  });
  const points = (place: number) =>
    own.flatMap(({ time, values }) => (values[place] === null ? [] : [{ time, value: values[place]! }]));
  const last = own.at(-1)?.time ?? state.live.time;
  const range = { from: last - 60_000, to: last };
  const limit = state.live.temperatures.find(({ label, critical }) => critical !== null && SENSOR.test(label))?.critical;
  const { memoryUsed, memoryTotal } = gpu;
  const programs = gpu.programs ?? [];
  const most = programs[0]?.memory || 1;
  return (
    <>
      <Groups>
        <View>
          {cards}
          <Headline value={gpu.usage === null ? '–' : share(gpu.usage)} below={clean(gpu.name)} lines={1} old={old} />
          <LastMinute
            state={state}
            what="Use of the card"
            format={share}
            samples={own.map(({ time, values }) => ({ time, values: [values[0]!] }))}
            top={100}
            scale={{ upper: '100%' }}
          />
        </View>
        <View>
          {gpu.celsius === null ? null : (
            <Lane
              range={range}
              lane={{
                name: 'Heat',
                points: points(1),
                top: limit ?? 100,
                value: () => [heat(gpu.celsius!, scale), limit ? `of ${heat(limit, scale)}` : undefined],
              }}
            />
          )}
          {gpu.watts === null ? null : (
            <Lane
              range={range}
              lane={{
                name: 'Power',
                points: points(2),
                top: niceTop(Math.max(1, ...points(2).map(({ value }) => value)), 10),
                value: () => [power(gpu.watts!)],
              }}
            />
          )}
        </View>
      </Groups>
      <Sheet>
        {memoryUsed === null ? null : (
          <View>
            <SectionTitle
              title="Memory of the card"
              note={memoryTotal === null ? size(memoryUsed) : partOf(memoryUsed, memoryTotal)}
            />
            <PartsBar
              parts={programs.length ? programs.map((program) => program.memory) : [memoryUsed]}
              whole={memoryTotal ?? memoryUsed}
            />
            {programs.map((program, place) => (
              <ShareRow
                key={program.name}
                name={program.name}
                title={clean(program.name)}
                part={memoryTotal === null ? undefined : share(percent(program.memory, memoryTotal))}
                value={size(program.memory)}
                share={program.memory / most}
                color={LAYERS[Math.min(place, 5)]}
                onPress={() => open(program.name)}
              />
            ))}
          </View>
        )}
        <Recorded index={index} />
      </Sheet>
    </>
  );
}

function Recorded({ index }: { index: number }) {
  const { connection } = useEntry();
  const name = usePick(connection, ({ live }) => (live.gpus[index] ?? live.gpus[0])?.name ?? '');
  const asleep = usePick(connection, ({ live }) => (live.gpus[index] ?? live.gpus[0])?.asleep ?? false);
  return (
    <RecordedSection
      id={`gpu ${name}`}
      by="cpu"
      label="Use of the card over time"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['gpu.used_percent'] });
        return all.find(({ label }) => label === name)?.points ?? [];
      }}
      draw={(found, span) => {
        // Where only the card has nothing, it slept. Not at the start, where the records can begin.
        const slept = found.length
          ? holes(
              found.map(({ time }) => time),
              span.range,
              span.step,
            ).filter(({ from }) => from > span.range.from)
          : [];
        const figures = summary(found);
        return {
          samples: together([found]),
          top: 100,
          scale: { upper: '100%' },
          value: ({ values }) => share(values[0]!),
          figures: figures
            ? [
                { name: slept.length || asleep ? 'Average while awake' : 'Average', value: share(figures.average) },
                { name: 'Peak', value: share(figures.peak) },
              ]
            : undefined,
          gaps: slept.map((gap) => ({ ...gap, why: 'asleep' as const })),
        };
      }}
    />
  );
}
