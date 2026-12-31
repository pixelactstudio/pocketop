// Disks: what is read and written now and by whom, how full and how well each one is, and what was
// recorded.
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { share, speed, speedParts } from '@pocketop/client/format.ts';
import { percent, sum } from '@pocketop/client/live.ts';
import { diskWords, healthRow, samplesOf, together } from '@pocketop/client/measures.ts';
import { busiestPrograms, slices } from '@pocketop/client/programs.ts';
import { summary } from '@pocketop/client/range.ts';
import { combine, niceTop } from '@pocketop/client/series.ts';

import { useAlerts, useMachineState } from '@/machines';
import { LastMinute } from '@/ui/last-minute';
import { useEntry } from '@/ui/machine';
import { MachinePage } from '@/ui/page';
import { ofWhom, useOpenPage, useOpenProgram } from '@/ui/program-rows';
import { RecordedSection } from '@/ui/recorded-section';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline } from '@/ui/stage';
import { useFrame, useWatch } from '@/ui/use-live';
import { BarRow, TitleOfTwoColumns, TwoValuesRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { disks: true, busiest: true };
/** With more disks, each one gets one line less. */
const ROOMY = 4;

export default function Disks() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title="Disks" state={frame} live>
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
  const alerts = useAlerts(connection);
  const openPage = useOpenPage();
  const openProgram = useOpenProgram();
  const { disks } = state.live;
  const read = speedParts(sum(disks, (disk) => disk.readRate));
  const fullest = [...disks].sort((a, b) => percent(b.used, b.total) - percent(a.used, a.total));
  const roomy = disks.length <= ROOMY;
  // Of many disks, only those with bad news. Where no drive tells anything, nothing stands here.
  const told = disks.some(({ health }) => health) ? fullest.filter(({ health }) => roomy || health?.failing) : [];
  const samples = samplesOf(state.recent, 'disks', (live) => [
    sum(live.disks, (disk) => disk.readRate),
    sum(live.disks, (disk) => disk.writeRate),
  ]);
  const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values.map(Number))), 1024);
  const { programs } = busiestPrograms(state.live);
  const using = slices(programs, 'disk', 3, 0).slices;
  return (
    <>
      <Groups>
        <View>
          <Headline
            value={read.number}
            unit={`${read.unit} read`}
            below={`${speed(sum(disks, (disk) => disk.writeRate))} written`}
            keys
            old={state.status !== 'online'}
          />
          <LastMinute state={state} what="Reading" format={speed} samples={samples} top={top} scale={{ upper: speed(top) }} />
        </View>
      </Groups>
      <Sheet>
        <View>
          <SectionTitle
            title={disks.length === 1 ? '1 disk' : `${disks.length} disks`}
            note={roomy ? undefined : 'fullest first'}
          />
          {disks.length === 0 ? <Says text="This machine tells of no disks." /> : null}
          {fullest.map((disk) => {
            const alert = alerts.find((one) => one.subject === disk.mount);
            const used = percent(disk.used, disk.total);
            const words = diskWords(disk);
            return (
              <BarRow
                key={disk.mount}
                title={clean(disk.mount)}
                value={share(used)}
                share={used / 100}
                sign={disk.health?.failing || alert?.severity === 'critical' ? 'critical' : alert ? 'warning' : undefined}
                beside={roomy ? undefined : words.brief}
                note={roomy ? words.fill : undefined}
                note2={roomy ? words.activity : undefined}
                onPress={() => openPage('disk', { mount: disk.mount })}
              />
            );
          })}
        </View>
        {told.length > 0 ? (
          <View>
            <SectionTitle title="Health of the drives" />
            {told.map((disk) => {
              const { value, second } = healthRow(disk);
              return (
                <FactRow
                  key={disk.mount}
                  name={clean(disk.mount)}
                  second={clean(second)}
                  value={value}
                  sign={disk.health?.failing ? 'critical' : undefined}
                  onPress={() => openPage('disk', { mount: disk.mount })}
                />
              );
            })}
          </View>
        ) : null}
        {using.length > 0 ? (
          <View>
            <TitleOfTwoColumns title="Using it now" first="Read" last="Written" />
            {using.map((slice) => {
              const program = programs.find((one) => one.name === slice.name)!;
              return (
                <TwoValuesRow
                  key={slice.name}
                  name={slice.name}
                  inside={program.container ?? program.service}
                  title={clean(slice.name)}
                  second={ofWhom(program)}
                  first={speed(slice.readRate)}
                  last={speed(slice.writeRate)}
                  columns={['read', 'written']}
                  onPress={() => openProgram(slice.name)}
                />
              );
            })}
          </View>
        ) : null}
        <Recorded />
      </Sheet>
    </>
  );
}

/** All disks added up. */
function Recorded() {
  const { connection } = useEntry();
  return (
    <RecordedSection
      id="disks"
      by="disk"
      label="Reading and writing over time"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['disk.read_rate', 'disk.write_rate'] });
        const of = (metric: string) => combine(all.filter((series) => series.metric === metric), 'sum');
        return { read: of('disk.read_rate'), written: of('disk.write_rate') };
      }}
      draw={({ read, written }) => {
        const [reads, writes] = [summary(read), summary(written)];
        const top = niceTop(Math.max(1024, reads?.peak ?? 0, writes?.peak ?? 0), 1024);
        const figure = (name: string, first: number, second: number) => {
          const { number, unit } = speedParts(first);
          return { name, value: number, unit: `${unit} read`, second: { value: speed(second), unit: 'written' } };
        };
        return {
          samples: together([read, written]),
          top,
          scale: { upper: speed(top) },
          value: ({ values: [first, second] }) =>
            (first ?? 0) >= (second ?? 0) ? `${speed(first ?? 0)} read` : `${speed(second!)} written`,
          figures:
            reads && writes
              ? [figure('Average', reads.average, writes.average), figure('Peak', reads.peak, writes.peak)]
              : undefined,
        };
      }}
    />
  );
}
