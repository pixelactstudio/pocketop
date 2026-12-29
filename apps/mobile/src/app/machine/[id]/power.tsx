// Power: what the processor and the graphics cards draw now, the energy over time with its cost,
// and this month of all machines. Only what a machine measures.
import { StyleSheet, View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { allPower, averagePerDay, ENERGY_STEP, hourOf, kwh, kwhByPart, kwhPer, monthOf, POWER } from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import { energyParts, midnight, money, moneyParts, power, share } from '@pocketop/client/format.ts';
import { sum, watts, type Live } from '@pocketop/client/live.ts';
import { samplesOf } from '@pocketop/client/measures.ts';
import { YEAR_STEP } from '@pocketop/client/range.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { costOf } from '@/lib/settings';
import { useMachines, useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { TwoFigures, type FigureOfRange } from '@/ui/graphs/frame';
import { LastMinute } from '@/ui/last-minute';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { RecordedSection, type Span } from '@/ui/recorded-section';
import { SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { BarRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { cpu: true, gpus: true };
const HOUR = 3_600_000;
const DAY = 24 * HOUR;

export default function Power() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  const measured = usePick(connection, ({ live }) => watts(live) !== null);
  return (
    <MachinePage title="Power" state={frame} live>
      {frame.live.time === 0 ? (
        <Waiting state={frame} />
      ) : !measured ? (
        <Says text="This machine does not measure its power." />
      ) : (
        <Now />
      )}
    </MachinePage>
  );
}

/** Watts of the processor and of the graphics cards, null for what is not measured. */
function partsOf({ cpu, gpus }: Live): [number | null, number | null] {
  const cards = gpus.flatMap((gpu) => (typeof gpu.watts === 'number' ? [gpu.watts] : []));
  return [cpu?.watts ?? null, cards.length ? sum(cards, (card) => card) : null];
}

function Now() {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const [processor, graphics] = partsOf(state.live);
  const total = (processor ?? 0) + (graphics ?? 0);
  // The empty third part keeps the colours of the first two.
  const samples = samplesOf(state.recent, 'cpu', (live) => {
    const [processor, graphics] = partsOf(live);
    return processor === null && graphics === null ? null : [processor ?? 0, graphics ?? 0, 0];
  });
  const top = niceTop(Math.max(1, ...samples.map(({ values }) => values[0]! + values[1]!)), 10);
  const what =
    processor === null ? 'Graphics card' : graphics === null ? 'Processor' : 'Processor and graphics card';
  const parts = [
    { name: 'Processor', watts: processor, color: 'layer1' as const },
    { name: 'Graphics card', watts: graphics, color: 'layer2' as const },
  ].filter((part) => part.watts !== null);
  const most = Math.max(1, ...parts.map((part) => part.watts!));
  return (
    <>
      <Groups>
        <View>
          <Headline value={power(total)} below={`${what}, not the whole computer`} old={state.status !== 'online'} />
          <LastMinute
            state={state}
            what="Power"
            format={(value) => power(value)}
            layers
            samples={samples}
            top={top}
            scale={{ upper: power(top) }}
          />
        </View>
      </Groups>
      <Sheet>
        <View>
          <SectionTitle title="By part" />
          {parts.map((part) => (
            <BarRow
              key={part.name}
              title={part.name}
              swatch={part.color}
              color={part.color}
              value={power(part.watts!)}
              share={part.watts! / most}
            />
          ))}
        </View>
        <Recorded />
        <Month />
      </Sheet>
    </>
  );
}

/** How long one bar is, from when the bars go and how close the values are asked for. */
function planOf(name: Span['name'], now: number) {
  switch (name) {
    case 'Hour':
      return { from: now - HOUR, step: 60_000, lasting: 5 * 60_000, start: (time: number) => Math.floor(time / 300_000) * 300_000, end: now };
    case 'Day':
      return { from: hourOf(now - 23 * HOUR), step: ENERGY_STEP, lasting: HOUR, start: hourOf, end: hourOf(now) + HOUR };
    case 'Week':
    case 'Month':
      return {
        from: midnight(now, name === 'Week' ? -6 : -29),
        step: ENERGY_STEP,
        lasting: DAY,
        start: (time: number) => midnight(time),
        end: midnight(now, 1),
      };
    case 'Year': {
      const date = new Date(monthOf(now));
      const from = new Date(date.getFullYear(), date.getMonth() - 11, 1).getTime();
      const end = new Date(date.getFullYear(), date.getMonth() + 1, 1).getTime();
      return { from, step: YEAR_STEP, lasting: 30 * DAY, start: monthOf, end };
    }
  }
}

const TOTALS = { Hour: 'Last hour', Day: 'Today', Week: '7 days', Month: '30 days', Year: '12 months' };

function Recorded() {
  const { connection } = useEntry();
  const cost = costOf(useSettings());
  return (
    <RecordedSection
      id="power"
      by="cpu"
      label="Energy over time"
      load={async ({ name }) => {
        const now = Date.now();
        const plan = planOf(name, now);
        // Today also stands beside yesterday.
        const from = name === 'Day' ? Math.min(plan.from, midnight(now, -1)) : plan.from;
        const series = await inSteps((query) => connection.history(query), POWER, { from, to: now }, plan.step);
        return { points: allPower(series), plan, now };
      }}
      draw={({ points, plan, now }, { name }) => {
        const { from, step, lasting, start, end } = plan;
        const today = midnight(now);
        const shown = points.filter(({ time }) => time >= from);
        const bars = kwhPer(shown, step, now, start);
        const top = niceTop(Math.max(0.001, ...bars.map((bar) => bar.kwh)), 10);
        const inDay = name === 'Day';
        const total = kwh(inDay ? points.filter(({ time }) => time >= today) : shown, step, now);
        const before = kwh(points.filter(({ time }) => time >= midnight(now, -1) && time < today), step, now);
        const figure = (title: string, value: number): FigureOfRange => {
          const { number, unit } = energyParts(value);
          return { name: title, value: number, unit };
        };
        const beside = (): FigureOfRange => {
          if (cost) {
            const { number, unit } = moneyParts(total * cost.price, cost.currency);
            return { name: 'Cost of these parts', value: number, unit };
          }
          if (inDay) return { ...figure('Yesterday', before), color: 'layer5' };
          return name === 'Hour'
            ? { name: 'Average', value: power((total * 1000 * HOUR) / (now - from)) }
            : figure('Average a day', averagePerDay(total, from, now));
        };
        return {
          samples: bars.map((bar) => ({ time: bar.time + lasting / 2, values: [bar.kwh] })),
          kind: 'bars' as const,
          lasting,
          range: { from, to: end },
          top,
          scale: { upper: `${top < 1 ? Number(top.toPrecision(1)) : top} kWh` },
          value: ({ values }) => `${energyParts(values[0]!).number} kWh`,
          figures: [
            inDay && !cost ? { ...figure(TOTALS[name], total), color: 'layer3' as const } : figure(TOTALS[name], total),
            beside(),
          ] as const,
          keys: inDay && cost ? [{ color: 'layer3' as const, name: 'Today' }, { color: 'layer5' as const, name: 'Yesterday' }] : undefined,
          barColor: inDay ? (time: number) => (time >= today ? 'layer3' : 'layer5') : undefined,
        };
      }}
    />
  );
}

/** This month of all machines that are reached now. */
function Month() {
  const machines = useMachines();
  const { connection } = useEntry();
  const online = usePick(connection, ({ status }) => status === 'online');
  const cost = costOf(useSettings());
  const now = useNow();
  const reached = machines.map((entry) => `${entry.machine.fingerprint} ${entry.connection.state.status}`).join();
  const { data } = useAnswer(`power month ${reached} ${Math.floor(now / HOUR)}`, online, async () => {
    const range = { from: monthOf(Date.now()), to: Date.now() };
    return Promise.all(
      machines.map(async ({ machine, connection }) => {
        const id = machine.fingerprint;
        if (connection.state.status !== 'online') return { id, name: machine.name, kwh: null, why: 'Offline' };
        try {
          const series = await inSteps((query) => connection.history(query), POWER, range, ENERGY_STEP);
          return { id, name: machine.name, kwh: kwhByPart(series, ENERGY_STEP, range.to).total, why: 'Not measured' };
        } catch {
          return { id, name: machine.name, kwh: null, why: 'Not read' };
        }
      }),
    );
  });
  if (!data) {
    return (
      <View>
        <SectionTitle title="This month" />
        <WaitingRow />
      </View>
    );
  }
  const total = sum(data, (one) => one.kwh ?? 0);
  const all = energyParts(total);
  const second = cost
    ? { ...moneyParts(total * cost.price, cost.currency), name: 'Cost of these parts' }
    : { ...energyParts(averagePerDay(total, monthOf(now), now)), name: 'Average a day' };
  const sorted = [...data].sort((a, b) => (b.kwh ?? -1) - (a.kwh ?? -1));
  return (
    <View>
      <SectionTitle title="This month" note={cost ? `${money(cost.price, cost.currency)} for 1 kWh` : undefined} />
      <View style={styles.figures}>
        <TwoFigures
          figures={[
            { name: 'All machines', value: all.number, unit: all.unit },
            { name: second.name, value: second.number, unit: second.unit },
          ]}
        />
      </View>
      {sorted.map(({ id, name, kwh, why }) => {
        const part = kwh === null || total === 0 ? 0 : kwh / total;
        return (
          <BarRow
            key={id}
            title={clean(name)}
            beside={kwh === null ? why : cost ? money(kwh * cost.price, cost.currency) : share(part * 100)}
            value={kwh === null ? '–' : `${energyParts(kwh).number} kWh`}
            share={part}
          />
        );
      })}
      <Text kind="secondLine" color="textQuiet" style={styles.says}>
        {`Only processors and graphics cards. ${cost ? 'The electricity bill is higher.' : 'The rest of a computer is not in it.'}`}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  figures: { paddingBottom: space.inner },
  says: { paddingHorizontal: space.margin, paddingTop: space.inner },
});
