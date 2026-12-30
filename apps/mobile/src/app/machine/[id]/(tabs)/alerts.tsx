// The tab Alerts: what fires now, or what is nearest to a limit, then the last 7 days and the ways
// to the rules, the receivers and the quiet hours. What is ignored on this phone shows here as well.
import { use, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { AlertRule, Metric } from '@pocketop/protocol';
import { lastAlertText, nearest, onOffText, quietText, RANK, together } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { same, testsOf } from '@pocketop/client/condition.ts';
import type { State } from '@pocketop/client/connection.ts';
import { pastAlerts } from '@pocketop/client/events.ts';
import { since } from '@pocketop/client/format.ts';
import { ticksOf } from '@pocketop/client/measures.ts';
import { needsOf, valuesOf } from '@pocketop/client/readings.ts';
import { repeated } from '@pocketop/client/said.ts';
import { nowText, valueText } from '@pocketop/client/sentence.ts';
import { lately, laneName } from '@pocketop/client/watching.ts';

import AlertPage from '@/app/machine/[id]/alert';
import Repeated from '@/app/machine/[id]/repeated';
import { ALERT_EVENTS } from '@/lib/notifications';
import { useAlerts, useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { AlertStage, Lasted } from '@/ui/alert-stage';
import { Choosing, useFirstChosen } from '@/ui/choosing';
import { AlertRows, isAlertOf, pageOfAlerts, useOpenAlerts, WhenFired } from '@/ui/fired-list';
import { Stage } from '@/ui/fold';
import { TimeAxis } from '@/ui/graphs/frame';
import { Lane } from '@/ui/graphs/lanes';
import { ListAndPage } from '@/ui/list-page';
import { useAnswer, useEntry } from '@/ui/machine';
import { MachineBar } from '@/ui/machine-bar';
import { StateWord } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { liveOf, LostLine, Page } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { QuietHours } from '@/ui/quiet-hours';
import { usePull } from '@/ui/pull';
import { ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { useFrame, usePresent, useWatch } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const DAY = 86_400_000;
/** Of the last days. The page of events has all. */
const MOST_ROWS = 20;
const MOST_EVENTS = 1000;

export default function Alerts() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const pull = usePull(connection, frame, true);
  const { bottom } = useSafeAreaInsets();
  // With nothing firing there is nothing to choose, and the page has its stage and its sheet.
  const firing = useAlerts(connection).length > 0;
  return (
    <ListAndPage when={firing} render={({ page }) => (page === 'repeated' ? <Repeated /> : <AlertPage />)}>
      <Page
        pull={pull}
        toastBottom={88 + bottom}
        top={
          <>
            <MachineBar live={liveOf(frame)} />
            <LostLine state={frame} />
          </>
        }
      >
        {frame.live.time === 0 ? <Waiting state={frame} /> : <Contents frame={frame} />}
      </Page>
    </ListAndPage>
  );
}

function Contents({ frame }: { frame: State }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const now = useNow();
  const alerts = useAlerts(connection);
  const online = frame.status === 'online';
  const rules = useAnswer(frame.old ? null : `rules ${frame.edits}`, online, () => connection.rules());
  const receivers = useAnswer(frame.old ? null : `receivers ${frame.edits}`, online, () => connection.receivers());
  const recording = useAnswer(frame.tooOldFor.includes('recording') ? null : 'recording', online, () =>
    connection.recording(),
  );
  // The events include that an alert fired or was over, so a change means there are new ones.
  const key = `alert events ${alerts.map(({ rule, subject, since }) => `${rule} ${subject} ${since}`).join()}`;
  const events = useAnswer(key, online, () =>
    connection.events({ from: Date.now() - 14 * DAY, to: Date.now() }, MOST_EVENTS, ALERT_EVENTS),
  );
  const [quiet, setQuiet] = useState(false);

  const week = { from: now - 7 * DAY, to: now };
  const past = usePresent(connection, rules.data, pastAlerts(events.data ?? [], alerts));
  const firing = past
    .filter(({ to }) => to === null)
    .sort((a, b) => RANK[b.severity] - RANK[a.severity] || b.from - a.from);
  const [worst] = firing;
  const firingNow = repeated(firing);
  const before = past.filter(({ to }) => to !== null && to > week.from);
  const ended = repeated(before);
  const openAlerts = useOpenAlerts();
  const several = worst ? together(firingNow, worst) : null;

  const names = receivers.data?.map(({ name }) => clean(name)) ?? null;
  const broken = receivers.data?.some(({ problem }) => problem !== null) ?? false;

  // Beside the page of an alert, the list holds all of them and nothing stands above it.
  const beside = use(Choosing) !== null;
  useFirstChosen(firingNow[0] && pageOfAlerts(firingNow[0]), (chosen) => past.some((one) => isAlertOf(chosen, one)));

  return (
    <>
      {beside ? null : (
        <Stage>
          {worst && several ? (
            <StateWord
              state={worst.severity === 'critical' ? 'failed' : worst.severity}
              word={several.word}
              second={since(several.since, now)}
            >
              <Lasted alert={{ ...worst, from: several.since }} />
            </StateWord>
          ) : worst ? (
            // The rule says what to draw.
            rules.data || rules.error || frame.old || !online ? (
              <AlertStage
                alert={worst}
                rule={rules.data?.find(({ settings }) => settings.name === worst.rule) ?? null}
                fired={past.filter((one) => one.rule === worst.rule && one.subject === worst.subject)}
                old={!online}
                onPress={() => openAlerts(firingNow[0]!)}
              />
            ) : (
              <View accessible accessibilityLabel="Reading" style={styles.wait} />
            )
          ) : (
            <Calm online={online} rules={rules.data} />
          )}
        </Stage>
      )}
      <Sheet tabs style={beside ? undefined : styles.sheet}>
        {/* One alone stands on the stage already. */}
        {firingNow.length > 1 && !beside ? (
          <View>
            <SectionTitle title="Firing now" />
            <AlertRows groups={firingNow} />
          </View>
        ) : null}
        <View>
          <SectionTitle
            title={worst && !beside ? 'Before, in 7 days' : 'Last 7 days'}
            note={events.data && ended.length === 0 && !beside ? 'Nothing fired' : undefined}
            link={ended.length > MOST_ROWS ? { label: `All ${before.length}`, onPress: () => open('events') } : undefined}
          />
          {events.data ? (
            <>
              <WhenFired alerts={beside ? [...firing, ...before] : before} range={week} axis="Week" />
              <AlertRows groups={beside ? [...firingNow, ...ended.slice(0, MOST_ROWS)] : ended.slice(0, MOST_ROWS)} />
            </>
          ) : (
            <>
              {/* Beside the page of an alert, what fires has its row here, also without the events. */}
              {beside ? <AlertRows groups={firingNow} /> : null}
              {events.error ? (
                <Says text={cleanText(events.error, 300)} onRetry={events.reload} />
              ) : !online && frame.status !== 'connecting' ? (
                <Says text="Shown when the machine answers again." />
              ) : (
                <WaitingRow />
              )}
            </>
          )}
        </View>
        <View>
          <ListRow
            icon="rules"
            title="Rules"
            second={rules.data ? onOffText(rules.data) : undefined}
            onPress={() => open('rules')}
          />
          <ListRow
            icon={names?.length === 0 ? 'muted' : 'receivers'}
            title="Receivers"
            second={names ? names.join(', ') || 'Nobody gets a message' : undefined}
            sign={names?.length === 0 || broken ? 'warning' : undefined}
            onPress={() => open('receivers')}
          />
          {recording.data ? (
            <ListRow
              icon="asleep"
              title="Quiet hours"
              second={quietText(recording.data.values.quietHours)}
              onPress={() => setQuiet(true)}
            />
          ) : null}
        </View>
      </Sheet>
      {recording.data ? (
        <QuietHours
          visible={quiet}
          recording={recording.data}
          state={frame}
          onClose={() => setQuiet(false)}
          onChanged={recording.reload}
        />
      ) : null}
    </>
  );
}

/** Nothing fires: when something did the last time, and what is nearest to its limit. */
function Calm({ online, rules }: { online: boolean; rules: AlertRule[] | null }) {
  const { connection } = useEntry();
  const now = useNow();
  const { data: last } = useAnswer('last alert', online, async () => {
    const events = await connection.events({ from: 0, to: Date.now() }, 1, ['alertFiring']);
    return events.sort((a, b) => b.time - a.time)[0] ?? null;
  });
  const second = last ? lastAlertText(last, now) : undefined;
  return (
    <View>
      <StateWord state="fine" word="No alert" second={second} />
      {rules ? <Nearest rules={rules} /> : null}
    </View>
  );
}

/** The three values that come nearest to the limit of a rule, over the last 24 hours. */
function Nearest({ rules }: { rules: AlertRule[] }) {
  const { connection } = useEntry();
  const { scale } = useSettings();
  const now = useNow();
  const [width, setWidth] = useState(0);
  useWatch(connection, needsOf(rules.filter(({ on }) => on).map(({ settings }) => testsOf(settings.when))));
  const state = useMachineState(connection);

  const near = nearest(rules, state.live);
  const metrics = [...new Set(near.map((one) => one.test!.what as Metric))].sort();
  const { data } = useAnswer(
    metrics.length > 0 ? `nearest ${metrics.join()} ${Math.floor(now / 300_000)}` : null,
    state.status === 'online',
    async () => {
      const range = lately(DAY);
      return { range, series: await connection.history({ range, points: 240, metrics }) };
    },
  );
  if (!data || near.length === 0) return null;

  return (
    <View onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
      <SectionTitle title="Nearest to a limit" note="last 24 hours" />
      {near.map((one) => {
        const { what, compare, limit } = one.test!;
        const found = data.series.find(({ metric, label }) => metric === what && (label === '' || same(label, one.name)));
        const points = (found?.points ?? []).map(({ time, average }) => ({ time, value: average }));
        const below = compare.startsWith('<');
        const value = valuesOf(state.live, what).find(({ name }) => same(name, one.name))?.value ?? one.value!;
        return (
          <Lane
            key={`${what} ${one.name}`}
            range={data.range}
            lane={{
              name: clean(laneName(what, one.name)),
              points,
              top: below ? Math.max(limit, ...points.map((point) => point.value)) * 1.1 : limit,
              value: () => [nowText(what, value, scale), `${below ? 'limit' : 'of'} ${valueText(what, limit, scale)}`],
            }}
          />
        );
      })}
      <TimeAxis range={data.range} ticks={ticksOf('Day', data.range).ticks} width={width} />
    </View>
  );
}

const styles = StyleSheet.create({
  wait: { height: 320 },
  // The sheet begins below the graph, or below the lines of the other alerts.
  sheet: { marginTop: 12 },
});
