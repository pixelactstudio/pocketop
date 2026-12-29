// One alert, firing or over: its value or state, what was said and ran then, who got a message, and
// when the same happened before.
import { useLocalSearchParams } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import type { AlertRule, Event, ReceiverInfo } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { testsOf } from '@pocketop/client/condition.ts';
import type { State } from '@pocketop/client/connection.ts';
import { pastAlerts, thingOf, type PastAlert } from '@pocketop/client/events.ts';
import { clock, clockExactly, date, dateAndYear, day, midnight, weekday } from '@pocketop/client/format.ts';
import { topApps, type By } from '@pocketop/client/measures.ts';
import { kindLabel } from '@pocketop/client/receivers.ts';
import { isQuiet, minutesAhead } from '@pocketop/client/recording.ts';
import { shortService } from '@pocketop/client/running.ts';
import { capital, thingKey } from '@pocketop/client/said.ts';
import { ruleShort } from '@pocketop/client/sentence.ts';
import { thingLabel } from '@pocketop/client/watching.ts';

import { numberOf } from '@/lib/links';
import { ALERT_EVENTS } from '@/lib/notifications';
import { useAlerts } from '@/machines';
import { useSettings } from '@/settings';
import { AlertStage } from '@/ui/alert-stage';
import { ReceiverRow } from '@/ui/alerts';
import { TimeRows, WhenFired } from '@/ui/fired-list';
import { Stage } from '@/ui/fold';
import { LogLine } from '@/ui/logs';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { FactRow, ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const DAY = 86_400_000;
const MOST_EVENTS = 5000;
const MOST_BEFORE = 5;

export default function AlertPage() {
  const { rule: name = '', subject = '', since = '' } = useLocalSearchParams<{
    rule?: string;
    subject?: string;
    since?: string;
  }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const alerts = useAlerts(connection);
  const online = frame.status === 'online';
  const at = numberOf(since) ?? 0;

  const rules = useAnswer(frame.old ? null : `rules ${frame.edits}`, online, () => connection.rules());
  const firingKey = alerts.map((alert) => alert.since).join();
  const events = useAnswer(`alert of ${name} ${subject} ${at} ${firingKey}`, online, () => {
    const to = Date.now();
    const newYear = new Date(new Date(to).getFullYear(), 0, 1).getTime();
    return connection.events({ from: Math.min(newYear, (at || to) - DAY), to }, MOST_EVENTS, ALERT_EVENTS);
  });

  // A rule on memory has no subject, but its events name the thing of its message.
  const same = pastAlerts(events.data ?? [], alerts).filter(
    (one) => one.rule === name && (subject === '' || thingKey(one) === thingKey({ subject, message: '' })),
  );
  // A link can carry the time since the condition held, and the rule fires only later, after as long
  // as it waits. So it is the first one that was not over then.
  const own = same.filter((one) => subject === '' || one.subject === subject);
  const alert = at
    ? [...own].reverse().find(({ from, to }) => (to ?? Infinity) >= at && from - at < DAY)
    : own.find(({ to }) => to === null);
  const rule = rules.data?.find(({ settings }) => settings.name === name) ?? null;

  return (
    <MachinePage title={capital(clean(name))} state={frame}>
      {alert && (rules.data || rules.error || frame.old || !online) ? (
        <Shown alert={alert} rule={rule} same={same} events={events.data ?? []} state={frame} />
      ) : events.error ? (
        <Sheet>
          <Says text={cleanText(events.error, 300)} onRetry={events.reload} />
        </Sheet>
      ) : events.data && !events.loading && !alert ? (
        <Sheet>
          <Says text="This alert is not recorded any more." />
        </Sheet>
      ) : (
        <Waiting state={frame} />
      )}
    </MachinePage>
  );
}

function Shown({
  alert,
  rule,
  same,
  events,
  state,
}: {
  alert: PastAlert;
  rule: AlertRule | null;
  /** All times of this rule and thing that are known, this one among them. */
  same: PastAlert[];
  events: Event[];
  state: State;
}) {
  const now = useNow();
  const online = state.status === 'online';
  const condition = rule ? testsOf(rule.settings.when) : null;
  const what = condition?.state ?? condition?.tests[0]?.what ?? null;

  const year = new Date(alert.from).getFullYear();
  const before = same.filter((one) => one.from < alert.from && new Date(one.from).getFullYear() === year);
  const times = before.length === 1 ? 'once' : before.length === 2 ? 'twice' : `${before.length} times`;

  return (
    <>
      <Stage>
        <AlertStage alert={alert} rule={rule} fired={same} old={!online} />
      </Stage>
      <Sheet>
        {what?.startsWith('service ') && alert.subject ? <Said alert={alert} state={state} /> : null}
        <Ran alert={alert} by={byOf(what)} online={online} />
        {rule ? <MessageTo alert={alert} rule={rule} events={events} state={state} /> : null}
        <ThisAlert alert={alert} rule={rule} what={what} />
        {before.length > 0 ? (
          <View>
            <SectionTitle title="Before" note={`${times} in ${year}`} />
            <WhenFired
              alerts={before}
              range={{ from: new Date(year, 0, 1).getTime(), to: Math.max(now, new Date(year + 1, 0, 1).getTime()) }}
              axis="Year"
            />
            <TimeRows alerts={before.slice(0, MOST_BEFORE)} />
          </View>
        ) : null}
      </Sheet>
    </>
  );
}

/** What "What ran at …" names first. */
function byOf(what: string | null): By {
  const area = what?.split('.')[0];
  if (area === 'memory' || area === 'swap') return 'memory';
  return area === 'disk' || area === 'network' ? area : 'cpu';
}

/** The last lines of a service around the moment it failed. */
function Said({ alert, state }: { alert: PastAlert; state: State }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const online = state.status === 'online';
  const may = state.permissions.logs;
  const old = state.tooOldFor.includes('logs');
  const { data, error, reload } = useAnswer(
    may && !old ? `said ${alert.subject} ${alert.from}` : null,
    online,
    () => connection.logs({ service: alert.subject, before: alert.from + 60_000, limit: 3 }),
  );
  if (old) return null;
  const log = () => open('logs', { service: alert.subject, time: String(alert.from) });
  if (!may) return <ListRow icon="lock" title="Log" second="This phone may not read it" onPress={log} />;
  return (
    <View>
      <SectionTitle title="What it said" link={{ label: 'Log', onPress: log }} />
      {data ? (
        data.map((line, index) => (
          <LogLine
            key={`${line.time} ${index}`}
            time={clockExactly(line.time)}
            source={clean(line.source)}
            text={cleanText(line.message, 500)}
            severity={line.severity === 'critical' ? 'error' : line.severity}
            onPress={log}
          />
        ))
      ) : error ? (
        <Says text={cleanText(error, 300)} onRetry={reload} />
      ) : (
        <WaitingRow />
      )}
      {data?.length === 0 ? <Says text="It wrote nothing." /> : null}
    </View>
  );
}

function Ran({ alert, by, online }: { alert: PastAlert; by: By; online: boolean }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const now = useNow();
  const { from } = alert;
  const { data } = useAnswer(`ran at ${from} ${by}`, online, async () =>
    topApps((await connection.processesAt(from)).processes, by),
  );
  const near = from > midnight(now, -6);
  const when =
    midnight(from) === midnight(now)
      ? `at ${clock(from)}`
      : `on ${near ? weekday(from) : date(from)} at ${clock(from)}`;
  return (
    <ListRow
      icon="history"
      title={`What ran ${when}`}
      second={data?.map(clean).join(', ') || (data ? 'Nothing was recorded then' : undefined)}
      onPress={() => open('history', { time: String(from) })}
    />
  );
}

/** Who the rule tells, and when this alert was told. Whether it arrived is not known. */
function MessageTo({
  alert,
  rule,
  events,
  state,
}: {
  alert: PastAlert;
  rule: AlertRule;
  events: Event[];
  state: State;
}) {
  const { machine, connection } = useEntry();
  const open = useOpenPage();
  const now = useNow();
  const online = state.status === 'online';
  const receivers = useAnswer(state.old ? null : `receivers ${state.edits}`, online, () => connection.receivers());
  const recording = useAnswer(state.tooOldFor.includes('recording') ? null : 'recording', online, () =>
    connection.recording(),
  );
  const status = useAnswer('status', online, () => connection.status());
  // The alert began before the rule fired, when the rule waits for a while.
  const told = events
    .filter(
      (event) =>
        event.kind === 'alertFiring' &&
        event.subject === alert.rule &&
        (event.about ?? thingOf(event.message)) === (alert.subject || thingOf(alert.message)) &&
        event.time >= alert.from &&
        event.time <= (alert.to ?? now),
    )
    .reduce((first, event) => Math.min(first, event.time), Infinity);
  const time = told === Infinity ? alert.from : told;
  // What is not critical waits for the end of the quiet hours, so this was not the time. They follow
  // the clock on the wall of the machine. Where one of the two is unknown, no time stands here.
  const hours = recording.data?.values.quietHours;
  const ahead = minutesAhead(status.data?.utcOffset, now);
  const waited =
    alert.severity !== 'critical' &&
    (hours === undefined || (hours !== null && (ahead === null || isQuiet(hours, time, ahead))));
  const near = midnight(time) === midnight(now) ? clock(time) : `${time > midnight(now, -6) ? weekday(time) : date(time)} ${clock(time)}`;
  const known = (name: string): ReceiverInfo | undefined => receivers.data?.find((one) => one.name === name);

  return (
    <View>
      <SectionTitle title="Message to" />
      {rule.goesTo.length === 0 ? <Says text="Nobody. No receiver takes this rule." /> : null}
      {rule.goesTo.map((name) => {
        const receiver = known(name);
        return (
          <ReceiverRow
            key={name}
            name={receiver?.kind ?? name}
            title={clean(name)}
            second={
              receiver
                ? [clean(kindLabel(receiver.kind)), receiver.inFile && 'in the config file'].filter(Boolean).join(', ')
                : undefined
            }
            value={waited ? undefined : near}
            onPress={() => open('receiver', { name })}
          />
        );
      })}
      {ahead && rule.goesTo.length > 0 ? (
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          {`${machine.name} has another time than this phone. It was ${clock(time + ahead * 60_000)} there.`}
        </Text>
      ) : null}
    </View>
  );
}

function ThisAlert({ alert, rule, what }: { alert: PastAlert; rule: AlertRule | null; what: string | null }) {
  const { scale } = useSettings();
  const open = useOpenPage();
  const now = useNow();
  const label = what ? thingLabel(what) : null;
  const stamp = (time: number) =>
    `${new Date(time).getFullYear() === new Date(now).getFullYear() ? day(time) : dateAndYear(time)}, ${clock(time)}`;
  const pages: Record<string, () => void> = {
    Disk: () => open('disk', { mount: alert.subject }),
    Service: () => open('service', { name: alert.subject }),
    Container: () => open('container', { name: alert.subject }),
    Process: () => open('app', { name: alert.subject }),
    Sensor: () => open('heat'),
    Fan: () => open('heat'),
    'Graphics card': () => open('gpu'),
    Network: () => open('network'),
    Battery: () => open('battery'),
    Core: () => open('cpu'),
  };
  return (
    <View>
      <SectionTitle title="This alert" />
      <FactRow
        name="Rule"
        value={capital(cleanText(rule ? ruleShort(rule, scale) : alert.rule, 200))}
        onPress={rule ? () => open('rule', { name: alert.rule }) : undefined}
      />
      {label && alert.subject ? <FactRow name={label} value={clean(shortService(alert.subject))} onPress={pages[label]} /> : null}
      <FactRow name={alert.to === null ? 'Fires since' : 'Fired'} value={stamp(alert.from)} />
      {alert.to === null ? null : <FactRow name="Ended" value={stamp(alert.to)} />}
    </View>
  );
}

const styles = StyleSheet.create({ note: { paddingHorizontal: space.margin, paddingTop: space.mark } });
