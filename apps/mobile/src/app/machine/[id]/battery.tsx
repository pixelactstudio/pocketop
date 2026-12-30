// Battery: how full it is and until when it lasts, what goes in or out, and what was recorded.
import { View } from 'react-native';
import { batteryEnd, batterySince, batteryTimes } from '@pocketop/client/battery.ts';
import { clock, count, power, share, span } from '@pocketop/client/format.ts';
import { samplesOf } from '@pocketop/client/measures.ts';
import { busiestPrograms, byUse } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { useMachineState } from '@/machines';
import { AheadGraph } from '@/ui/graphs/ahead';
import { Lane } from '@/ui/graphs/lanes';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { ProgramRows, useOpenRunning } from '@/ui/program-rows';
import { RecordedSection } from '@/ui/recorded-section';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, SmallFigure } from '@/ui/stage';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { batteries: true, busiest: true };
const DAY = 86_400_000;

export default function Battery() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  const has = usePick(connection, ({ live }) => live.batteries.length > 0);
  return (
    <MachinePage title="Battery" state={frame} live>
      {frame.live.time === 0 ? (
        <Waiting state={frame} />
      ) : !has ? (
        <Says text="This machine shows no battery." />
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
  const now = useNow();
  const battery = state.live.batteries[0];
  const isDischarging = battery?.state === 'discharging';
  const { data: since } = useAnswer(
    battery ? `battery since ${battery.state} ${Math.floor(now / 300_000)}` : null,
    state.status === 'online',
    async () => {
      const range = { from: Date.now() - DAY, to: Date.now() };
      const series = await connection.history({ range, points: 500, metrics: ['battery.discharging'] });
      return batterySince(series[0]?.points ?? [], isDischarging);
    },
  );
  if (!battery) {
    return (
      <Sheet>
        <Recorded />
      </Sheet>
    );
  }
  const old = state.status !== 'online';
  const doing = { charging: 'Charging', discharging: 'On battery', full: 'Full', idle: 'Not charging' }[battery.state];
  const moves = battery.state === 'charging' || isDischarging;
  const end = batteryEnd(battery, state.live.time);
  const isCharging = battery.state === 'charging';
  const watts = samplesOf(state.recent, 'batteries', (live) => {
    const found = live.batteries[0]?.watts;
    return typeof found === 'number' ? [found] : null;
  }).map(({ time, values }) => ({ time, value: Math.abs(values[0]!) }));
  const last = state.live.time;
  const { processes, programs } = busiestPrograms(state.live);
  return (
    <>
      <Groups>
        <View>
          <Headline
            value={share(battery.percent)}
            below={moves && since ? `${doing} since ${clock(since)}` : doing}
            old={old}
          >
            {end === null ? null : (
              <SmallFigure value={span(end - state.live.time)} label={isCharging ? 'until full' : 'left'} />
            )}
          </Headline>
          {end === null || old ? null : (
            <AheadGraph
              from={battery.percent}
              to={isCharging ? 100 : 0}
              charging={isCharging}
              times={['Now', clock((last + end) / 2), `${isCharging ? 'Full' : 'Empty'} ${clock(end)}`]}
              label={`${isCharging ? 'Full' : 'Empty'} at ${clock(end)}, now ${share(battery.percent)}`}
            />
          )}
        </View>
        {battery.watts === null ? null : (
          <Lane
            range={{ from: last - 60_000, to: last }}
            lane={{
              name: isCharging ? 'Going in' : 'Going out',
              points: watts,
              top: niceTop(Math.max(1, ...watts.map(({ value }) => value)), 10),
              value: () => [power(Math.abs(battery.watts!), 1)],
            }}
          />
        )}
      </Groups>
      <Sheet>
        {battery.health === null && battery.cycles === null ? null : (
          <View>
            <SectionTitle title="Capacity" />
            {battery.health === null ? null : <FactRow name="Holds" value={`${share(battery.health)} of its original capacity`} />}
            {battery.cycles === null ? null : <FactRow name="Charge cycles" value={count(battery.cycles)} />}
          </View>
        )}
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
      id="battery"
      by="cpu"
      label="Charge of the battery over time"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['battery.percent', 'battery.discharging'] });
        const percent = all.find(({ metric }) => metric === 'battery.percent');
        const discharging = all.find(
          ({ metric, label }) => metric === 'battery.discharging' && label === percent?.label,
        );
        return { percent: percent?.points ?? [], discharging: discharging?.points ?? [] };
      }}
      draw={({ percent, discharging }, { step }) => {
        const down = new Map(discharging.map(({ time, average }) => [time, average >= 0.5]));
        const samples = percent.map(({ time, average }, index) => {
          const isDown = down.get(time) ?? false;
          const wasDown = index > 0 ? (down.get(percent[index - 1]!.time) ?? false) : isDown;
          // Where it changes, both lines have the point, so that they meet.
          return { time, values: [isDown || wasDown ? average : null, !isDown || !wasDown ? average : null] };
        });
        const times = batteryTimes(discharging, percent, step);
        return {
          samples,
          colors: ['accent', 'charging'] as const,
          top: 100,
          scale: { upper: '100%' },
          value: ({ values }) => share((values[0] ?? values[1])!),
          figures: percent.length
            ? [
                { name: 'On battery', value: span(times.onBattery), color: 'accent' as const },
                { name: 'Charging', value: span(times.charging), color: 'charging' as const },
              ]
            : undefined,
        };
      }}
    />
  );
}
