// One alert, firing or over: its value or state with the time around it, what was said and ran then,
// who got a message, how to silence it, and when the same happened before.
import { byOf, firedParts, rangeOf, toldAt, toldText, waited } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { same, testsOf } from '@pocketop/client/condition.ts';
import { thingOf, type PastAlert } from '@pocketop/client/events.ts';
import { clock, clockExactly, date, dateAndYear, day, midnight, since, span, weekday } from '@pocketop/client/format.ts';
import { isAlike, isIgnored } from '@pocketop/client/ignored.ts';
import { topApps } from '@pocketop/client/measures.ts';
import { needsOf, valuesOf } from '@pocketop/client/readings.ts';
import { kindLabel } from '@pocketop/client/receivers.ts';
import { minutesAhead } from '@pocketop/client/recording.ts';
import { shortService } from '@pocketop/client/running.ts';
import { capital, saidOf, thingKey, timesText } from '@pocketop/client/said.ts';
import { nowText, ruleSentence, valueText } from '@pocketop/client/sentence.ts';
import { boundsOf, metricOf, presentText, thingLabel, unitWord } from '@pocketop/client/watching.ts';
import type { AlertRule, Event } from '@pocketop/protocol';
import { Link, type LinkProps } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { Band, RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, Fold, LinkItem } from '../parts/rows.tsx';
import { Figure, Figures, Head } from '../parts/stage.tsx';
import { Answer, NotAllowed, Nothing, useMay } from '../parts/states.tsx';
import { useAsk, useStatus, useWatch } from '../use.ts';
import { useReceivers, useRecording, useRules } from './data.ts';
import { bringBack, ignore, useIgnored } from './ignored.ts';

const POINTS = 240;

/** The address of one alert. */
export const alertSearch = ({ rule, subject, from }: PastAlert) => ({ rule, subject: subject || undefined, since: from });

export const Sign = ({ severity }: { severity: PastAlert['severity'] }) => (
  <span className={`alerts-sign ${severity}`} title={capital(severity)}>
    <Icon name={severity} />
    <span className="sr">{capital(severity)}: </span>
  </span>
);

/** `14:02`, `3 Dec, 14:02`, or with the year when it is another one. */
export const stamp = (time: number, now: number) =>
  midnight(time) === midnight(now)
    ? clock(time)
    : `${new Date(time).getFullYear() === new Date(now).getFullYear() ? day(time) : dateAndYear(time)}, ${clock(time)}`;

// ---- Rows of a list of alerts.

/** `Disk /backup: 95% used`, with the value as it is now. */
function useLine() {
  const { state } = useScreen();
  const rules = useRules().data;
  // As it is: it may begin with the name of a service or a file.
  return (alert: PastAlert) =>
    saidOf(
      cleanText(
        alert.to === null
          ? presentText(alert, rules?.find(({ settings }) => settings.name === alert.rule), state.live, 'C')
          : alert.message,
        200,
      ),
    ).line;
}

export function AlertRow({ alert, value, second }: { alert: PastAlert; value: string; second?: string }) {
  const { machine } = useScreen();
  const line = useLine();
  return (
    <LinkItem
      to="/machines/$id/alerts"
      params={{ id: machine.id }}
      search={alertSearch(alert)}
      mark={
        <span className="circle">
          <Sign severity={alert.severity} />
        </span>
      }
      name={line(alert)}
      second={second ?? capital(clean(alert.rule))}
      value={<span className="quiet">{value}</span>}
    />
  );
}

/** The alerts of one rule about one thing: one row, which opens the alert or all its times. */
export function GroupRow({ group, range }: { group: readonly [PastAlert, ...PastAlert[]]; range?: string }) {
  const { machine, now } = useScreen();
  const line = useLine();
  const [one] = group;
  const name = capital(clean(one.rule));
  if (group.length === 1) {
    const lasted = one.to === null ? 'fires' : `lasted ${span(one.to - one.from)}`;
    return <AlertRow alert={one} value={stamp(one.from, now)} second={`${name}, ${lasted}`} />;
  }
  return (
    <LinkItem
      to="/machines/$id/alerts/past"
      params={{ id: machine.id }}
      search={{ rule: one.rule, thing: thingKey(one), range }}
      mark={
        <span className="circle">
          <Sign severity={one.severity} />
        </span>
      }
      name={line(one)}
      second={`${name}, ${timesText(one.message, group.length).toLowerCase()}`}
      value={<span className="quiet">{stamp(one.from, now)}</span>}
    />
  );
}

// ---- On the stage.

type Shown = {
  alert: PastAlert;
  /** Undefined when the rule was removed, or the machine does not tell it. */
  rule: AlertRule | undefined;
  /** Every time that this rule fired for this thing, for the strip. */
  fired: readonly PastAlert[];
  /** Several services that failed, said as one. */
  several?: { word: string; since: number } | null;
};

export function AlertStage(shown: Shown) {
  const condition = shown.rule ? testsOf(shown.rule.settings.when) : null;
  const test = condition && !condition.state ? condition.tests[0]! : null;
  return (
    <div className="alerts-stage">
      {test && metricOf(test.what) ? <ValueStage {...shown} rule={shown.rule!} /> : <StateStage {...shown} />}
    </div>
  );
}

/** `Disk almost full, since Fri 16:34`. Without the rule where the word above says the same. */
function useSaidSince({ rule, from, to }: PastAlert, first = from, word = ''): string {
  const { now } = useScreen();
  const when = to === null ? since(first, now) : `${stamp(from, now)} to ${stamp(to, now)}`;
  const name = capital(clean(rule));
  return name.toLowerCase() === word.toLowerCase() ? capital(when) : `${name}, ${when}`;
}

/** Why it fires, in the words of its rule. */
function Reason({ rule }: { rule: AlertRule | undefined }) {
  const { machine } = useScreen();
  const sentence = rule && ruleSentence(rule, 'C', clean);
  if (!rule) return null;
  return (
    <p className="alerts-reason quiet">
      {sentence ?? clean(rule.settings.when)}{' '}
      <Link to="/machines/$id/alerts/rules/$name" params={{ id: machine.id, name: rule.settings.name }} className="alerts-link">
        The rule
      </Link>
    </p>
  );
}

const lasted = ({ from, to }: PastAlert, now: number) => ({
  name: to === null ? 'Firing for' : 'Lasted',
  value: span((to ?? now) - from),
});

function ValueStage({ alert, rule }: Shown & { rule: AlertRule }) {
  const { connection, state, online, now } = useScreen();
  const said = useSaidSince(alert);
  const condition = testsOf(rule.settings.when)!;
  const { what, compare, limit } = condition.tests[0]!;
  const firing = alert.to === null;
  useWatch(needsOf([condition]));
  const isThing = (name: string) => name === '' || same(name, alert.subject);
  const live = online ? (valuesOf(state.live, what).find(({ name }) => isThing(name))?.value ?? null) : null;
  const asked = useAsk(
    `alert graph ${what} ${alert.subject} ${alert.from} ${alert.to}`,
    async () => {
      const range = rangeOf(alert, Date.now());
      const series = await connection.history({ range, points: POINTS, metrics: [metricOf(what)!] });
      return { range, points: series.find(({ label }) => isThing(label))?.points ?? [] };
    },
    { every: firing ? 60_000 : 0 },
  );
  const points = asked.data?.points ?? [];
  const start = points.find(({ time }) => time >= alert.from)?.average ?? null;
  const value = firing ? (live ?? points.at(-1)?.average ?? null) : start;
  // The word behind the number already says "free".
  const text = value === null ? '–' : nowText(what, value, 'C').replace(/ free$/, '');
  const format = (value: number) => valueText(what, value, 'C');
  const bounds = boundsOf(what, points.map((point) => point.average), limit);
  const thing = clean(thingOf(alert.message));

  return (
    <>
      <Head name={thing} beside={<Figures figures={[lasted(alert, now), { name: 'Limit', value: format(limit) }]} />}>
        <Figure number={text} unit={unitWord(what) || undefined} />
        <p className="below">
          <Sign severity={alert.severity} />
          <span>{said}</span>
        </p>
      </Head>
      <Reason rule={rule} />
      <div className="alerts-graph">
        <Answer of={asked} height={200}>
          {({ range, points }) => (
            <RecordedGraph
              name={`${thing} around the alert`}
              lines={[{ points }]}
              format={format}
              {...bounds}
              range={range}
              limit={{ value: limit, below: compare.startsWith('<'), severity: alert.severity === 'critical' ? 'critical' : 'warning' }}
              marks={[{ time: alert.from, severity: alert.severity, text: 'The alert began' }]}
            />
          )}
        </Answer>
      </div>
    </>
  );
}

function StateStage({ alert, rule, fired, several }: Shown) {
  const { now } = useScreen();
  const { thing, what } = saidOf(cleanText(alert.message, 200));
  const word = several?.word ?? (what || capital(clean(alert.rule)));
  const said = useSaidSince(alert, several?.since, word);
  const range = rangeOf(alert, now);
  const parts = firedParts(fired, range)
    .filter(({ state }) => state === 'failed')
    // What only informs is not red.
    .map((part) => (alert.severity === 'info' ? { ...part, state: 'running' as const } : part));
  return (
    <>
      <Head name={several ? clean(alert.rule) : thing} beside={<Figures figures={[lasted(alert, now)]} />}>
        <p className="state">
          <Sign severity={alert.severity} />
          <span>{word}</span>
        </p>
        <p className="below">{said}</p>
      </Head>
      <Reason rule={rule} />
      <div className="alerts-graph alerts-strip">
        <Band
          range={range}
          parts={parts}
          bad={alert.severity === 'critical' ? 'critical' : 'warning'}
          label={`When this alert fired in the time shown, ${parts.length === 1 ? 'once' : `${parts.length} times`}`}
        />
      </div>
    </>
  );
}

// ---- What may have caused it.

/** The last lines of a service around the moment it failed. */
function SaidThen({ alert }: { alert: PastAlert }) {
  const { machine, connection, state } = useScreen();
  const may = useMay('logs');
  const old = state.tooOldFor.includes('logs');
  const asked = useAsk(may && !old ? `said ${alert.subject} ${alert.from}` : 'nothing said', async () =>
    may && !old ? connection.logs({ service: alert.subject, before: alert.from + 60_000, limit: 3 }) : [],
  );
  if (old) return null;
  return (
    <Section
      title="What it said"
      aside={
        may ? (
          <Link to="/machines/$id/logs" params={{ id: machine.id }} search={{ service: alert.subject, time: alert.from }} className="button">
            Log
          </Link>
        ) : null
      }
    >
      {may ? (
        <Answer of={asked} rows={3}>
          {(lines) =>
            lines.length ? (
              <ul className="alerts-lines">
                {lines.map((line, i) => (
                  <li key={i} className={line.severity}>
                    <time>{clockExactly(line.time)}</time>
                    <span>{cleanText(line.message, 500)}</span>
                  </li>
                ))}
              </ul>
            ) : (
              <Nothing>It wrote nothing.</Nothing>
            )
          }
        </Answer>
      ) : (
        <NotAllowed right="logs" />
      )}
    </Section>
  );
}

function RanThen({ alert, what }: { alert: PastAlert; what: string | null }) {
  const { machine, connection, now } = useScreen();
  const { from } = alert;
  const by = byOf(what);
  const { data } = useAsk(`ran at ${from} ${by}`, async () => topApps((await connection.processesAt(from)).processes, by));
  const at =
    midnight(from) === midnight(now)
      ? `at ${clock(from)}`
      : `on ${from > midnight(now, -6) ? weekday(from) : date(from)} at ${clock(from)}`;
  return (
    <LinkItem
      to="/machines/$id/history/at/$time"
      params={{ id: machine.id, time: String(from) }}
      icon="history"
      name={`What ran ${at}`}
      second={data?.map(clean).join(', ') || (data ? 'Nothing was recorded then' : undefined)}
      value={<Icon name="next" size={16} />}
    />
  );
}

const TIMES = ['', 'once', 'twice'];

function Before({ alert, same: all }: { alert: PastAlert; same: readonly PastAlert[] }) {
  const { machine, now } = useScreen();
  const year = new Date(alert.from).getFullYear();
  const before = all.filter((one) => one.from < alert.from && new Date(one.from).getFullYear() === year);
  if (!before.length) return null;
  const range = { from: new Date(year, 0, 1).getTime(), to: Math.min(now, new Date(year + 1, 0, 1).getTime()) };
  const count = TIMES[before.length] ?? `${before.length} times`;
  return (
    <Section title="Before" aside={<span className="quiet">{`${count} in ${year}`}</span>}>
      <div className="alerts-strip alerts-inline">
        <Band
          range={range}
          parts={firedParts(before, range).filter(({ state }) => state === 'failed')}
          bad={alert.severity === 'critical' ? 'critical' : 'warning'}
          label={`It fired ${count} before in ${year}`}
        />
      </div>
      <Fold items={before} keyOf={(one) => one.from}>
        {(one) => (
          <LinkItem
            to="/machines/$id/alerts"
            params={{ id: machine.id }}
            search={alertSearch(one)}
            name={stamp(one.from, now)}
            value={<span className="quiet">{one.to === null ? 'Fires' : span(one.to - one.from)}</span>}
          />
        )}
      </Fold>
    </Section>
  );
}

export function Causes({ alert, rule, same }: { alert: PastAlert; rule: AlertRule | undefined; same: readonly PastAlert[] }) {
  const condition = rule ? testsOf(rule.settings.when) : null;
  const what = condition?.state ?? condition?.tests[0]?.what ?? null;
  return (
    <>
      {(what ? what.startsWith('service ') : alert.message.startsWith('Service ')) && alert.subject ? <SaidThen alert={alert} /> : null}
      <RanThen alert={alert} what={what} />
      <Before alert={alert} same={same} />
    </>
  );
}

// ---- Beside it: the facts, who got a message, and how to silence it.

/** The page of the thing that a rule is about. */
function useThing(what: string | null, subject: string): [label: string, to: LinkProps | null] | null {
  const { machine } = useScreen();
  const label = what ? thingLabel(what) : null;
  if (!label || !subject) return null;
  const params = { id: machine.id };
  const pages: Record<string, LinkProps> = {
    Disk: { to: '/machines/$id/disks/$mount', params: { ...params, mount: subject } },
    Service: { to: '/machines/$id/running/service/$name', params: { ...params, name: subject } },
    Container: { to: '/machines/$id/running/container/$name', params: { ...params, name: subject } },
    Process: { to: '/machines/$id/running/app/$name', params: { ...params, name: subject } },
    Sensor: { to: '/machines/$id/heat', params },
    Fan: { to: '/machines/$id/heat', params },
    'Graphics card': { to: '/machines/$id/graphics', params },
    Network: { to: '/machines/$id/network', params },
    Battery: { to: '/machines/$id/battery', params },
    Core: { to: '/machines/$id/cpu', params },
  };
  return [label, pages[label] ?? null];
}

function ThisAlert({ alert, rule }: { alert: PastAlert; rule: AlertRule | undefined }) {
  const { machine, now } = useScreen();
  const condition = rule ? testsOf(rule.settings.when) : null;
  const thing = useThing(condition?.state ?? condition?.tests[0]?.what ?? null, alert.subject);
  const name = clean(shortService(alert.subject));
  return (
    <Section title="This alert">
      <Facts
        rows={[
          [
            'Rule',
            rule ? (
              <Link to="/machines/$id/alerts/rules/$name" params={{ id: machine.id, name: alert.rule }} className="alerts-link">
                {capital(clean(alert.rule))}
              </Link>
            ) : (
              `${capital(clean(alert.rule))}, not there any more`
            ),
          ],
          thing && [
            thing[0],
            thing[1] ? (
              <Link {...thing[1]} className="alerts-link">
                {name}
              </Link>
            ) : (
              name
            ),
          ],
          ['Severity', capital(alert.severity)],
          [alert.to === null ? 'Fires since' : 'Fired', stamp(alert.from, now)],
          alert.to !== null && ['Ended', stamp(alert.to, now)],
        ]}
      />
    </Section>
  );
}

/** Who the rule tells, and when this alert was told. Whether it arrived is not known. */
function MessageTo({ alert, rule, events }: { alert: PastAlert; rule: AlertRule; events: readonly Event[] }) {
  const { machine, connection, online, now } = useScreen();
  const receivers = useReceivers().data;
  const hours = useRecording().data?.values.quietHours;
  const ahead = minutesAhead(useStatus(connection, online)?.utcOffset, now);
  const time = toldAt(events, alert, now);
  // What is not critical waits for the end of the quiet hours, so this was not the time.
  const isLate = waited(alert.severity, hours, time, ahead);
  return (
    <Section title="Message to">
      {rule.goesTo.length === 0 ? <Nothing>Nobody. No receiver takes this rule.</Nothing> : null}
      <ul className="items">
        {rule.goesTo.map((name) => {
          const receiver = receivers?.find((one) => one.name === name);
          return (
            <li key={name}>
              <LinkItem
                to="/machines/$id/alerts/receivers/$name"
                params={{ id: machine.id, name }}
                mark={<ProgramMark name={receiver?.kind ?? name} inside={null} />}
                name={clean(name)}
                second={
                  receiver
                    ? [kindLabel(receiver.kind), receiver.inFile && 'in the config file', receiver.problem && 'does not work']
                        .filter(Boolean)
                        .join(', ')
                    : undefined
                }
                value={isLate ? undefined : <span className="quiet">{toldText(time, now)}</span>}
              />
            </li>
          );
        })}
      </ul>
      {ahead && rule.goesTo.length > 0 ? (
        <p className="quiet">
          {clean(machine.name)} has another time than this computer. It was {clock(time + ahead * 60_000)} there.
        </p>
      ) : null}
    </Section>
  );
}

const UNTIL = { change: 'until it changes', always: 'always' } as const;

/** Ignoring is this browser's own. Turning the rule off is the machine's. */
export function Silence({ alert, rule }: { alert: PastAlert; rule: AlertRule | undefined }) {
  const { machine, connection, state, online, now } = useScreen();
  const may = useMay('alerts');
  const ignored = useIgnored();
  const key = { machine: machine.id, rule: alert.rule, subject: alert.subject };
  // As the machine tells it now: ignoring "until it changes" goes by its time.
  const firing = state.alerts.find((one) => isAlike({ ...one, machine: machine.id }, key));
  if (alert.to !== null || !firing) return null;
  const entry = isIgnored(ignored, { ...firing, machine: machine.id }, now) ? ignored.find((one) => isAlike(one, key)) : undefined;
  const isSent = !!rule?.goesTo.length;
  return (
    <Section title="Silence">
      {entry ? (
        <>
          <p className="quiet">
            This browser ignores it {typeof entry.until === 'number' ? `until ${stamp(entry.until, now)}` : UNTIL[entry.until]}. It
            still fires{isSent ? ', and receivers still get its messages' : ''}.
          </p>
          <div className="actions">
            <button className="button" onClick={() => bringBack(machine.id, firing)}>
              Bring back
            </button>
          </div>
        </>
      ) : (
        <>
          <p className="quiet">
            Ignoring is only for this browser: the alert is no longer marked here
            {isSent ? ', and receivers still get its messages' : ''}.
          </p>
          <div className="actions">
            <button className="button" onClick={() => ignore(machine.id, firing, 'change')}>
              Ignore until it changes
            </button>
            <button className="button" onClick={() => ignore(machine.id, firing, 'day')}>
              Ignore for a day
            </button>
            <button className="button" onClick={() => ignore(machine.id, firing, 'always')}>
              Always ignore
            </button>
          </div>
        </>
      )}
      {rule && rule.source !== 'file' && rule.on && may ? (
        <div className="actions">
          <button
            className="button"
            disabled={!online}
            onClick={() =>
              askFirst({
                title: `Turn off the rule ${clean(rule.settings.name)}?`,
                text: `${clean(machine.name)} raises no alert of this rule until it is on again, and no receiver is told. This is for everybody, not only this browser.`,
                action: 'Turn it off',
                working: 'Turning it off…',
                done: `${clean(rule.settings.name)} is off`,
                run: () => connection.act({ type: 'switchRule', name: rule.settings.name, on: false }),
              })
            }
          >
            Turn the rule off
          </button>
        </div>
      ) : null}
    </Section>
  );
}

export function AlertFacts({ alert, rule, events }: { alert: PastAlert; rule: AlertRule | undefined; events: readonly Event[] }) {
  return (
    <>
      <ThisAlert alert={alert} rule={rule} />
      {rule ? <MessageTo alert={alert} rule={rule} events={events} /> : null}
      <Silence alert={alert} rule={rule} />
    </>
  );
}

/** The rule of an alert, once the rules are known. */
export function useRuleOf(name: string | undefined): AlertRule | undefined {
  const rules = useRules().data;
  return rules?.find(({ settings }) => settings.name === name);
}
