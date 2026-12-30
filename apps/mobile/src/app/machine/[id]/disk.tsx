// One disk: how full it is against the limit of its rule, what is read and written, what its drive
// says about itself, and how it filled up over time.
import { useLocalSearchParams } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import { aboutDisk } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { partOf, share, since, size, speed } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { diskLimit, momentText, samplesOf, together } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { saidOf } from '@pocketop/client/said.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { useAlerts, useMachineState } from '@/machines';
import { AlertMe } from '@/ui/alert-me';
import { AlertLine } from '@/ui/alerts';
import { DiskHealthFacts } from '@/ui/disk-health';
import { KeyLine } from '@/ui/graphs/frame';
import { LastMinute } from '@/ui/last-minute';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { RecordedSection, type SpanName } from '@/ui/recorded-section';
import { SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, SmallFigure } from '@/ui/stage';
import { space } from '@/ui/theme';
import { useFrame, usePresent, useWatch } from '@/ui/use-live';
import { Bar } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { disks: true };

/** What the first value of the graph is called. */
const AGO: Record<SpanName, string> = {
  Hour: 'An hour ago',
  Day: 'A day ago',
  Week: 'A week ago',
  Month: 'A month ago',
  Year: 'A year ago',
};

export default function Disk() {
  const { mount = '' } = useLocalSearchParams<{ mount?: string }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title={clean(mount)} state={frame} live>
      {frame.live.time === 0 ? (
        <>
          <Firing mount={mount} />
          <Waiting state={frame} />
        </>
      ) : (
        <Now mount={mount} />
      )}
    </MachinePage>
  );
}

function Firing({ mount }: { mount: string }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const now = useNow();
  const alert = useAlerts(connection).find((one) => one.subject === mount);
  const [said] = usePresent(connection, useRules(), alert ? [alert] : []);
  if (!alert) return null;
  return (
    <AlertLine
      severity={alert.severity === 'critical' ? 'critical' : 'warning'}
      text={saidOf(cleanText(said!.message, 200)).line}
      since={since(alert.since, now)}
      onPress={() => open('alert', { rule: alert.rule, subject: alert.subject, since: String(alert.since) })}
    />
  );
}

function useRules() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const ruled = !frame.tooOldFor.includes('rules');
  return useAnswer(ruled ? `rules ${frame.edits}` : null, frame.status === 'online', () => connection.rules()).data;
}

/** The limit of the rule about this disk, or nothing while it is not known. */
function useLimit(mount: string) {
  const rules = useRules();
  return rules ? diskLimit(rules, mount) : null;
}

function Now({ mount }: { mount: string }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const alert = useAlerts(connection).find((one) => one.subject === mount);
  const limit = useLimit(mount);
  const disk = state.live.disks.find((one) => one.mount === mount);
  if (!disk) {
    return (
      <>
        <Firing mount={mount} />
        <Says text="This disk is not there now." />
        <Sheet>
          <Recorded mount={mount} />
        </Sheet>
      </>
    );
  }
  const used = percent(disk.used, disk.total);
  const samples = samplesOf(state.recent, 'disks', (live) => {
    const own = live.disks.find((one) => one.mount === mount);
    return own ? [own.readRate, own.writeRate] : null;
  });
  const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values.map(Number))), 1024);
  return (
    <>
      <Groups>
        <View>
          <Firing mount={mount} />
          <Headline
            value={share(used)}
            below={partOf(disk.used, disk.total)}
            old={state.status !== 'online'}
          >
            {disk.inodesUsedPercent != null ? (
              <SmallFigure value={share(disk.inodesUsedPercent)} label="inodes used" />
            ) : null}
            <SmallFigure value={size(Math.max(0, disk.total - disk.used))} label="free" />
          </Headline>
          <View
            accessible
            accessibilityLabel={`${share(used)} full${limit ? `, the limit of the rule is ${share(limit.percent)}` : ''}`}
            style={styles.full}
          >
            <Bar
              share={used / 100}
              height={10}
              color={alert ? (alert.severity === 'critical' ? 'critical' : 'warningFill') : 'accent'}
              mark={limit ? limit.percent / 100 : undefined}
            />
          </View>
        </View>
        <View>
          <SectionTitle
            title="Read and written now"
            note={disk.busy != null ? `${share(disk.busy)} busy` : undefined}
          />
          <KeyLine
            entries={[
              { color: 'accent', name: `${speed(disk.readRate)} read` },
              { color: 'accentSecond', name: `${speed(disk.writeRate)} written` },
            ]}
          />
          <LastMinute state={state} what="Reading" format={speed} samples={samples} top={top} scale={{ upper: speed(top) }} />
        </View>
      </Groups>
      <Sheet>
        <AlertMe
          about={clean(mount)}
          second="When it gets too full"
          state={state}
          wishes={() => aboutDisk(mount, used)}
        />
        <DiskHealthFacts health={disk.health} level={state.level} />
        <Recorded mount={mount} />
      </Sheet>
    </>
  );
}

function Recorded({ mount }: { mount: string }) {
  const { connection } = useEntry();
  const limit = useLimit(mount);
  return (
    <RecordedSection
      id={`disk ${mount}`}
      by="disk"
      label="How full the disk was over time"
      initial="Year"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['disk.used_percent'] });
        return all.find(({ label }) => label === mount)?.points ?? [];
      }}
      draw={(found, span) => {
        const first = found[0];
        const all = summary(found);
        return {
          samples: together([found]),
          top: 100,
          scale: { upper: '100%' },
          value: ({ values }) => share(values[0]!),
          figures:
            first && all
              ? [
                  {
                    // The records can begin well after the span does.
                    name:
                      first.time - span.range.from < 2 * span.step
                        ? AGO[span.name]
                        : `At first, ${momentText(span.name, first.time)}`,
                    value: share(first.average),
                  },
                  { name: 'Highest', value: share(all.peak) },
                ]
              : undefined,
          limit: limit ? { value: limit.percent } : undefined,
          keys: limit
            ? [{ color: 'warningFill' as const, name: `Limit of the rule ${clean(limit.name)}, ${share(limit.percent)}` }]
            : undefined,
        };
      }}
    />
  );
}

const styles = StyleSheet.create({ full: { paddingHorizontal: space.margin, paddingVertical: space.inner } });
