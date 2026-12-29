// What the machine did and who did it: one line through all lanes, what ran at it, what used the
// most and what happened. A year shows as days.
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { Recording } from '@pocketop/protocol';
import { cleanText } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { clock, day, period } from '@pocketop/client/format.ts';
import {
  curvesOf,
  HISTORY_METRICS,
  opensAt,
  PAST_SPANS,
  shifted,
  SPAN_MS,
  windowOf,
  type PastSpan,
} from '@pocketop/client/past.ts';

import { copy } from '@/copy';
import { numberOf } from '@/lib/links';
import { Button, Segments } from '@/ui/button';
import { Stage } from '@/ui/fold';
import { POINTS, stepOf, type Past, type Recorded } from '@/ui/history-data';
import { Busiest, RanAt } from '@/ui/history-moment';
import { EventsPart, UsedMost } from '@/ui/history-summary';
import { Timeline } from '@/ui/history-timeline';
import { Year } from '@/ui/history-year';
import { useKept } from '@/ui/kept';
import { LogText } from '@/ui/logs';
import { useAnswer, useEntry } from '@/ui/machine';
import { MachineBar } from '@/ui/machine-bar';
import { StateWord } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { LostLine, Page, useSay } from '@/ui/page';
import { useForm } from '@/ui/panes';
import { usePull } from '@/ui/pull';
import { ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Halves, Sheet } from '@/ui/sheet';
import { Headline } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space, useTheme } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

type Looking = { span: PastSpan; end: number | null; moment: number | null };

const viewOf = (asked: number, now: number): Looking => ({
  span: 'Day',
  end: asked ? opensAt(asked, now) : null,
  moment: asked || null,
});

export default function History() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const pull = usePull(connection, frame, true);
  const { bottom } = useSafeAreaInsets();
  return (
    <Page
      toastBottom={88 + bottom}
      pull={pull}
      top={
        <>
          <MachineBar />
          <LostLine state={frame} live={false} />
        </>
      }
    >
      <Body />
    </Page>
  );
}

function Body() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const now = useNow();
  const online = frame.status === 'online';
  // Not while the app has just come back and connects again.
  const lost = frame.status === 'offline' || frame.status === 'refused';
  const { time } = useLocalSearchParams<{ time?: string }>();
  const [view, setView] = useKept('view', () => viewOf(numberOf(time) ?? 0, now));
  // A link to another moment moves the page that is already there.
  const [applied, setApplied] = useState(time);
  if (applied !== time) {
    setApplied(time);
    const moment = numberOf(time);
    if (moment) setView(viewOf(moment, now));
  }
  /** Goes up when this page turned the history on. */
  const [turned, setTurned] = useState(0);
  const table = useForm().form === 'table';
  const { data: status } = useAnswer(`status ${turned}`, online, () => connection.status());
  const knows = !frame.tooOldFor.includes('recording');
  const { data: recording } = useAnswer(knows ? `recording ${turned} ${Math.floor(now / 300_000)}` : null, online, () =>
    connection.recording(),
  );

  const { span, end } = view;
  const turn = span !== 'Year' && end === null ? Math.floor(now / Math.max(60_000, SPAN_MS[span] / 480)) : 0;
  const { data, error, reload } = useAnswer(
    span === 'Year' ? null : `history ${span} ${end} ${turn} ${turned}`,
    online,
    async (): Promise<Recorded> => {
      const past = span as Past;
      const range = windowOf(past, end, Date.now());
      const [series, events] = await Promise.all([
        connection.history({ range, points: POINTS[past], metrics: HISTORY_METRICS }),
        connection.events(range, 2000),
      ]);
      return { span: past, live: end === null, range, series, events };
    },
  );

  // An older agent only says it when it is asked for values.
  const off = recording ? !recording.values.history : /history is turned off/i.test(error ?? '');
  if (off) return <Off recording={recording} onTurnedOn={() => setTurned((before) => before + 1)} />;

  const oldest = status?.oldest ?? null;
  const spans = (
    <View style={styles.spans}>
      <Segments
        label="Span"
        options={PAST_SPANS}
        value={span}
        onChange={(next) => setView({ span: next, end: null, moment: null })}
      />
    </View>
  );

  if (span === 'Year') {
    return (
      <>
        <Year
          above={spans}
          oldest={oldest}
          onDay={(chosen) => {
            const next = new Date(chosen);
            next.setDate(next.getDate() + 1);
            setView({ span: 'Day', end: next.getTime() > now ? null : next.getTime(), moment: null });
          }}
        />
      </>
    );
  }

  const shown = data?.span === span ? data : null;
  if (!shown) {
    if (frame.status === 'refused' || (!online && frame.live.time === 0)) return <Waiting state={frame} />;
    // Nothing comes while the connection is lost, so no places stand there for it.
    if (lost) {
      return (
        <>
          {spans}
          <Says text="The history cannot be read without a connection." />
        </>
      );
    }
    return error ? (
      <>
        {spans}
        <Says text={cleanText(error, 300)} onRetry={reload} />
      </>
    ) : (
      <Reading above={spans} />
    );
  }

  const curves = curvesOf(shown.series);
  const step = stepOf(curves);
  const breaks = gaps(shown.events, curves.cpu);
  const { range } = shown;
  const moment = view.moment !== null && view.moment >= range.from && view.moment <= range.to ? view.moment : null;
  const young = oldest !== null && now - oldest < 7_200_000;
  const foot = !recording
    ? null
    : span === 'Day'
      ? `Recorded every ${period(recording.values.everySystem)}, processes every ${period(recording.values.everyProcesses)}`
      : span === 'Week'
        ? `Older than ${period(recording.values.keepRaw)}: averages of one minute`
        : null;

  const ran =
    curves.cpu.length === 0 ? (
      <Says text={young ? 'Nothing recorded yet. Recording started a moment ago.' : 'Nothing was recorded in this time.'} />
    ) : moment === null ? (
      <Busiest data={shown} curves={curves} onPick={(picked) => setView({ ...view, moment: picked })} />
    ) : (
      <RanAt data={shown} curves={curves} gaps={breaks} moment={moment} />
    );
  const most = young ? null : <UsedMost id={`${span} ${end} ${turn}`} range={range} span={span} />;
  const happened = <EventsPart events={shown.events} range={range} keptFor={recording?.values.keepEvents ?? '90d'} />;
  const how = foot ? (
    <Text kind="secondLine" color="textFaint" style={styles.foot}>
      {foot}
    </Text>
  ) : null;

  return (
    <>
      <Timeline
        above={spans}
        data={shown}
        lost={!online}
        curves={curves}
        gaps={breaks}
        moment={moment}
        since={oldest !== null && oldest > range.from + step ? oldest : null}
        earlier={oldest === null || oldest < range.from}
        onRest={(next) => setView({ ...view, moment: next })}
        onShift={(by) => {
          const moved = view.moment === null ? null : view.moment + by * SPAN_MS[span];
          setView({
            span,
            end: shifted(span, end, by, Date.now()),
            moment: moved !== null && moved <= Date.now() ? moved : null,
          });
        }}
        onYear={() => setView({ span: 'Year', end: null, moment: null })}
      />
      <Sheet tabs>
        {table ? (
          <Halves
            left={
              <>
                {ran}
                {happened}
              </>
            }
            right={
              <>
                {most}
                {how}
              </>
            }
          />
        ) : (
          <>
            {ran}
            {most}
            {happened}
            {how}
          </>
        )}
      </Sheet>
    </>
  );
}

/** The places are there before the values. */
function Reading({ above }: { above: ReactNode }) {
  const theme = useTheme();
  const now = useNow();
  return (
    <>
      <Stage>
        {above}
        <View accessible accessibilityLabel="Reading the history">
          <Headline name={day(now)} value={clock(now)} unit="now" />
          {['CPU', 'Memory', 'Network', 'Disk'].map((name) => (
            <View key={name} style={styles.lane}>
              <Text color="textQuiet" style={styles.laneName}>
                {name}
              </Text>
              <View style={[styles.block, { backgroundColor: theme.raised }]} />
            </View>
          ))}
        </View>
      </Stage>
      <Sheet tabs>
        <View>
          <SectionTitle title="Busiest moments" />
          <WaitingRow />
          <WaitingRow />
          <WaitingRow />
        </View>
      </Sheet>
    </>
  );
}

const LINE = 'enabled = true';

/** Nothing is recorded. Turns it on when this phone may, and otherwise says where. */
function Off({ recording, onTurnedOn }: { recording: Recording | null; onTurnedOn: () => void }) {
  const { machine, connection } = useEntry();
  const frame = useFrame(connection);
  const router = useRouter();
  const say = useSay();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const may =
    recording !== null && frame.permissions.settings && !recording.inFile.some((name) => /^history$/i.test(name));
  const turnOn = async () => {
    setBusy(true);
    setProblem(null);
    try {
      // The values of now, so that nothing else changes.
      const { values } = await connection.recording();
      await connection.setRecording(values, { ...values, history: true });
      say({ text: 'History is on' });
      onTurnedOn();
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <StateWord state="off" word="History is off" second="Nothing is recorded. What was recorded before is kept." />
      <Sheet tabs style={styles.off}>
        <View style={styles.how}>
          {may ? (
            <Button
              label={busy ? 'Turning it on' : 'Turn it on'}
              working={busy}
              off={frame.status !== 'online'}
              onPress={turnOn}
            />
          ) : (
            <>
              <Text kind="paragraph" color="textQuiet">
                To turn it on, set this in the config file of the machine, under [history]:
              </Text>
              <LogText>{LINE}</LogText>
              <Button kind="quiet" label="Copy the line" onPress={() => copy(LINE).then(() => say({ text: 'Copied' }))} />
            </>
          )}
          {problem ? <Says text={problem} /> : null}
        </View>
        {recording ? (
          <ListRow
            icon="history"
            title="What it records"
            second="What it keeps, how long, up to which size"
            onPress={() => router.push({ pathname: '/machine/[id]/records', params: { id: machine.fingerprint } })}
          />
        ) : null}
      </Sheet>
    </>
  );
}

const styles = StyleSheet.create({
  spans: { paddingHorizontal: space.margin, paddingTop: space.inner, paddingBottom: 4 },
  foot: { paddingHorizontal: space.margin },
  lane: { paddingBottom: 4 },
  laneName: { paddingHorizontal: space.margin, minHeight: 24 },
  block: { height: 44 },
  off: { marginTop: space.margin },
  how: { paddingHorizontal: space.margin, paddingTop: space.inner, gap: space.mark },
});
