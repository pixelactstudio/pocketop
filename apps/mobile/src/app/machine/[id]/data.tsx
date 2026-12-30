// What one app sent and received: how much, when, with which addresses, and what it is.
import { useLocalSearchParams } from 'expo-router';
import { View } from 'react-native';
import { placeName } from '@pocketop/client/addresses.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { hourOf } from '@pocketop/client/energy.ts';
import { midnight, size } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { appName, momentText, trafficPer } from '@pocketop/client/measures.ts';
import { shortService } from '@pocketop/client/running.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { DataFigures, useDataSpan } from '@/ui/data-used';
import { RecordedGraph } from '@/ui/graphs/recorded';
import { useAnswer, useEntry } from '@/ui/machine';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { FactRow, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { useFrame } from '@/ui/use-live';
import { TitleOfTwoColumns, TwoValuesRow } from '@/ui/values';
import { Says } from '@/ui/waiting';

const HOUR = 3_600_000;
/** The smallest step that fits every time zone and 30 days into one answer. */
const HALF_HOUR = HOUR / 2;
const DAY = 24 * HOUR;
/** The addresses that the machine used the most with, more are not read by anyone. */
const MOST = 100;

export default function Data() {
  const { app = '' } = useLocalSearchParams<{ app?: string }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const online = frame.status === 'online';
  const open = useOpenPage();
  const choice = useDataSpan();
  const { data, error, reload } = useAnswer(`data of ${app} ${choice.id}`, online, async () => {
    const range = choice.range();
    // Bars of an hour today, of a day otherwise.
    const [step, startOf] = choice.days === 1 ? [HOUR, hourOf] : [DAY, (time: number) => midnight(time)];
    const whole = { from: range.from, to: choice.days === 1 ? range.to : midnight(range.to, 1) };
    const [addresses, over] = await Promise.all([
      connection.usage(range, app),
      connection.state.tooOldFor.includes('usageOver')
        ? []
        : connection.usageOver({
            range: whole,
            by: 'app',
            names: [app],
            points: Math.ceil((whole.to - whole.from) / HALF_HOUR) + 1,
          }),
    ]);
    const points = over[0]?.points ?? [];
    const most = [...addresses].sort((a, b) => b.downBytes + b.upBytes - (a.downBytes + a.upBytes)).slice(0, MOST);
    // What the app is shows in the processes of its busiest time, also when it does not run now.
    const busiest = [...points].sort((a, b) => b.downBytes + b.upBytes - (a.downBytes + a.upBytes))[0];
    const [names, then] = await Promise.all([
      connection.state.tooOldFor.includes('names')
        ? new Map<string, string>()
        : connection.names(most.map(({ name }) => name)).catch(() => new Map<string, string>()),
      busiest ? connection.processesAt(Math.round(busiest.time + busiest.lasting / 2)).catch(() => null) : null,
    ]);
    const process = then?.processes.find((one) => appName(one.name) === app);
    // Not every byte has its address recorded, so the figures count what the bars show.
    const counted: { downBytes: number; upBytes: number }[] = points.length ? points : addresses;
    return {
      received: sum(counted, (one) => one.downBytes),
      sent: sum(counted, (one) => one.upBytes),
      addresses: most.map((one) => ({ ...one, shown: names.get(one.name) ?? one.name })),
      bars: trafficPer(points, startOf),
      range: whole,
      step,
      service: process?.service ?? null,
      user: process?.user ?? null,
    };
  });
  return (
    <MachinePage title={clean(app)} state={frame}>
      <Sheet>
        <View>
          <DataFigures {...choice} received={data?.received} sent={data?.sent} />
          {error && !data ? <Says text={cleanText(error, 300)} onRetry={reload} /> : null}
          {!data && !error ? <WaitingRow /> : null}
          {data ? <Bars {...data} /> : null}
        </View>
        {data && data.addresses.length > 0 ? (
          <View>
            <TitleOfTwoColumns title="Addresses" first="Received" last="Sent" keys={false} />
            {data.addresses.map((address) => (
              <TwoValuesRow
                key={address.name}
                title={clean(address.shown)}
                second={placeName(address.name) ?? undefined}
                first={size(address.downBytes)}
                last={size(address.upBytes)}
                columns={['received', 'sent']}
              />
            ))}
          </View>
        ) : null}
        {data && (data.service || data.user) ? (
          <View>
            {data.service ? (
              <FactRow name="Service" value={clean(shortService(data.service))} onPress={() => open('service', { name: data.service! })} />
            ) : null}
            {data.user ? <FactRow name="User" value={clean(data.user)} /> : null}
          </View>
        ) : null}
      </Sheet>
    </MachinePage>
  );
}

type Bar = { time: number; downBytes: number; upBytes: number };

/** One bar for each hour or day, with what went in the direction that was more. */
function Bars({ bars, range, step }: { bars: Bar[]; range: { from: number; to: number }; step: number }) {
  if (bars.length === 0) return null;
  // A bar stands in the middle of the time that it is about.
  const samples = bars.map((bar) => ({ time: bar.time + step / 2, values: [bar.downBytes + bar.upBytes] }));
  const top = niceTop(Math.max(1024, ...samples.map(({ values }) => values[0]!)), 1024);
  const kind = step === HOUR ? 'Day' : 'Year';
  const shown = { from: range.from, to: Math.max(range.to, samples.at(-1)!.time + step / 2) };
  const every = Math.max(1, Math.ceil((shown.to - shown.from) / step / 4));
  const ticks = [];
  for (let time = range.from; time < shown.to; time += every * step) {
    // A label at an edge would be cut off, so it ends or begins there.
    const align = time === range.from ? 'left' : time > shown.to - (shown.to - shown.from) * 0.06 ? 'right' : undefined;
    ticks.push({ time, label: momentText(kind, time), align } as const);
  }
  return (
    <RecordedGraph
      kind="bars"
      range={shown}
      samples={samples}
      // The largest bar, until a finger rests on another one.
      moment={samples.reduce((best, one) => (one.values[0]! > best.values[0]! ? one : best)).time}
      top={top}
      scale={{ upper: size(top) }}
      ticks={ticks}
      format={(time) => {
        const point = bars.find((one) => one.time + step / 2 === time)!;
        const [value, way] = point.upBytes >= point.downBytes ? [point.upBytes, 'sent'] : [point.downBytes, 'received'];
        return [momentText(kind, point.time), `${size(value)} ${way}`];
      }}
      onMoment={() => {}}
      label="Data over time"
    />
  );
}
