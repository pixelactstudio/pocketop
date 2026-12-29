// Everything about one alert, firing or over, beside its list or as a page: how long, the graph
// with its limit, what was said and ran then, the other times it fired, its rule, who got a message
// and how to silence it.
import { byOf, findAlert, rangeOf, signOf, toldAt, toldText, waited } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { same, testsOf } from '@pocketop/client/condition.ts';
import { pastAlerts, type PastAlert } from '@pocketop/client/events.ts';
import { clock, clockExactly, date, midnight, since, span, weekday } from '@pocketop/client/format.ts';
import { isAlike, isIgnored } from '@pocketop/client/ignored.ts';
import { topApps } from '@pocketop/client/measures.ts';
import { needsOf, valuesOf } from '@pocketop/client/readings.ts';
import { kindLabel } from '@pocketop/client/receivers.ts';
import { minutesAhead } from '@pocketop/client/recording.ts';
import { shortService } from '@pocketop/client/running.ts';
import { capital, thingKey, timesText } from '@pocketop/client/said.ts';
import { nowText, ruleSentence, valueText } from '@pocketop/client/sentence.ts';
import { boundsOf, metricOf, thingLabel, unitWord } from '@pocketop/client/watching.ts';
import type { AlertRule, Event, Severity } from '@pocketop/protocol';
import { Link, type LinkProps, useLocation, useSearch } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { useScreen } from '../context.ts';
import { RANGES } from '../graph.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { DetailHead } from '../parts/detail.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { Marks, RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Fold, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Failed, NotAllowed, Nothing, useMay, Waiting } from '../parts/states.tsx';
import { useScale } from '../prefs.ts';
import { useAsk, useStatus, useWatch } from '../use.ts';
import { ALERT_EVENTS, MOST_EVENTS, said, useReceivers, useRecording, useRules } from './data.ts';
import { bringBack, ignore, useIgnored } from './ignored.ts';
import { DAYS, pastRange, Sign, stamp, useAlertLink, useSaid } from './view.tsx';
import './alerts.css';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const POINTS = 240;

/** With `isFirst`, it only stands beside the list: nothing was opened, so nothing closes. */
function Head({ title, second, severity, isFirst }: { title: string; second?: string; severity?: Severity; isFirst: boolean }) {
  const mark = severity ? (
    <span className="circle">
      <Sign severity={severity} />
    </span>
  ) : undefined;
  if (!isFirst) return <DetailHead title={title} second={second} mark={mark} />;
  return (
    <header className="detail-head">
      {mark}
      <div className="words">
        <h2>{title}</h2>
        {second ? <p className="quiet">{second}</p> : null}
      </div>
    </header>
  );
}

type Figure = { name: string; value: string; unit?: string };

/** The value of a rule about a number, now or when the alert began, its limit and the time around it. */
function Value({ alert, rule, lasted, children }: { alert: PastAlert; rule: AlertRule; lasted: Figure; children: ReactNode }) {
  const { connection, state, online } = useScreen();
  const scale = useScale();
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
  const format = (value: number) => valueText(what, value, scale);
  return (
    <>
      <Figures
        figures={[
          lasted,
          {
            name: firing ? 'Now' : 'At the start',
            // The word behind the number already says "free".
            value: value === null ? '–' : nowText(what, value, scale).replace(/ free$/, ''),
            unit: (value !== null && unitWord(what)) || undefined,
          },
          { name: 'Limit', value: format(limit) },
        ]}
      />
      {children}
      <Answer of={asked} height={160}>
        {({ range, points }) => (
          <RecordedGraph
            name={`${clean(rule.settings.name)} around the alert`}
            lines={[{ points }]}
            format={format}
            {...boundsOf(what, points.map((point) => point.average), limit)}
            range={range}
            limit={{ value: limit, below: compare.startsWith('<'), severity: alert.severity === 'critical' ? 'critical' : 'warning' }}
            marks={[{ time: alert.from, severity: alert.severity, text: 'The alert began' }]}
            height={160}
          />
        )}
      </Answer>
    </>
  );
}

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

/** The page of the thing that a rule is about. */
function useThing(what: string | null, subject: string): { label: string; to: LinkProps } | null {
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
  const to = pages[label];
  return to ? { label, to } : null;
}

/** What a rule watches, the first where it is several things. */
const watched = (rule: AlertRule | undefined): string | null => {
  const condition = rule ? testsOf(rule.settings.when) : null;
  return condition?.state ?? condition?.tests[0]?.what ?? null;
};

/** Where to look next: the thing itself, and what ran when the alert began. */
function Onward({ alert, rule }: { alert: PastAlert; rule: AlertRule | undefined }) {
  const { machine, connection, now } = useScreen();
  const what = watched(rule);
  const thing = useThing(what, alert.subject);
  const { from } = alert;
  const by = byOf(what);
  const { data } = useAsk(`ran at ${from} ${by}`, async () => topApps((await connection.processesAt(from)).processes, by));
  const at =
    midnight(from) === midnight(now)
      ? `at ${clock(from)}`
      : `on ${from > midnight(now, -6) ? weekday(from) : date(from)} at ${clock(from)}`;
  const next = <Icon name="next" size={16} />;
  return (
    <ul className="items">
      {thing ? (
        <li>
          <LinkItem
            {...thing.to}
            {...(thing.label === 'Service'
              ? { mark: <ProgramMark name={shortService(alert.subject)} inside={alert.subject} kind="service" /> }
              : { icon: signOf(rule!.settings.when) })}
            name={`Open the ${thing.label.toLowerCase()}`}
            second={clean(shortService(alert.subject))}
            value={next}
          />
        </li>
      ) : null}
      <li>
        <LinkItem
          to="/machines/$id/history/at/$time"
          params={{ id: machine.id, time: String(from) }}
          icon="history"
          name={`What ran ${at}`}
          second={data?.map(clean).join(', ') || (data ? 'Nothing was recorded then' : undefined)}
          value={next}
        />
      </li>
    </ul>
  );
}

/** Every time that this rule fired for this thing. `all` has the latest first, and is from `words`. */
function Times({ alert, all, words }: { alert: PastAlert; all: readonly PastAlert[]; words: string | null }) {
  const { now } = useScreen();
  const link = useAlertLink();
  const earliest = all.at(-1)!.from;
  const isChosen = (one: PastAlert) => one.from === alert.from && one.subject === alert.subject;
  return (
    <Section title={timesText(alert.message, all.length)} aside={words ? <span className="quiet">{words}</span> : null}>
      <Marks
        // From the first of them, so that the line is not empty before it.
        range={{ from: now - Math.max(HOUR, (now - earliest) * 1.05), to: now }}
        marks={all}
        label={`When it fired, ${all.length} times`}
      />
      <div className="alerts-times-of">
        <Fold items={all} keyOf={(one) => `${one.subject} ${one.from}`} first={all.findIndex(isChosen) < 5 ? 5 : all.length}>
          {(one) => (
            <LinkItem
              {...link(one)}
              aria-current={isChosen(one) ? 'true' : undefined}
              name={stamp(one.from, now)}
              value={<span className="quiet">{one.to === null ? `Fires for ${span(now - one.from)}` : `Lasted ${span(one.to - one.from)}`}</span>}
            />
          )}
        </Fold>
      </div>
    </Section>
  );
}

/** The rule in a sentence, with the way to change it. */
function RuleSays({ rule, name }: { rule: AlertRule | undefined; name: string }) {
  const { machine } = useScreen();
  const scale = useScale();
  // Without the list of rules nothing says that this one is gone.
  const known = useRules().data !== undefined;
  if (!rule && !known) return null;
  return (
    <Section
      title="Rule"
      aside={
        rule ? (
          <Link to="/machines/$id/alerts/rules/$name" params={{ id: machine.id, name: rule.settings.name }} className="alerts-link">
            {capital(clean(rule.settings.name))}
          </Link>
        ) : null
      }
    >
      {rule ? (
        <p className="alerts-sentence">{ruleSentence(rule, scale, clean) ?? clean(rule.settings.when)}</p>
      ) : (
        <Nothing>The rule “{clean(name)}” is not there any more.</Nothing>
      )}
    </Section>
  );
}

/** Who the rule tells, and when this alert was told. Whether it arrived is not known. */
function MessageTo({ alert, rule, events }: { alert: PastAlert; rule: AlertRule; events: readonly Event[] }) {
  const { machine, connection, online, now } = useScreen();
  const scale = useScale();
  const receivers = useReceivers().data;
  const hours = useRecording().data?.values.quietHours;
  const ahead = minutesAhead(useStatus(connection, online)?.utcOffset, now);
  const time = toldAt(events, alert, now);
  // What is not critical waits for the end of the quiet hours, so this was not the time.
  const isLate = waited(alert.severity, hours, time, ahead);
  // The sentence of the rule already says that no message is sent.
  if (rule.goesTo.length === 0 && ruleSentence(rule, scale)) return null;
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
function Silence({ alert, rule }: { alert: PastAlert; rule: AlertRule | undefined }) {
  const { machine, connection, state, online, now } = useScreen();
  const may = useMay('alerts');
  const ignored = useIgnored();
  const key = { machine: machine.id, rule: alert.rule, subject: alert.subject };
  // The newest of them, as the machine tells it now: ignoring "until it changes" goes by its time,
  // and takes the earlier ones of the same thing with it.
  const firing = state.alerts
    .filter((one) => isAlike({ ...one, machine: machine.id }, key))
    .sort((a, b) => b.since - a.since)[0];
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

export function AlertDetail({ rule: name, subject, at, isFirst = false }: { rule: string; subject: string; at: number; isFirst?: boolean }) {
  const { connection, state, online, now } = useScreen();
  const { range } = useSearch({ strict: false }) as { range?: string };
  const isPast = useLocation({ select: (location) => location.pathname.includes('/alerts/past') });
  const rules = useRules();
  const words = useSaid();
  const events = useAsk(`alert ${name} ${subject} ${at} ${state.alerts.map(({ since }) => since).join()}`, () => {
    const to = Date.now();
    const newYear = new Date(new Date(to).getFullYear(), 0, 1).getTime();
    return connection.events({ from: Math.min(newYear, (at || to) - DAY), to }, MOST_EVENTS, ALERT_EVENTS);
  });
  const found = findAlert(pastAlerts((events.data ?? []) as Event[], state.alerts), name, subject, at);
  const all = found.same;
  // The one that began at this time, also where the one before it ended in the same moment.
  const alert = all.find((one) => one.from === at && (subject === '' || one.subject === subject)) ?? found.alert;
  const rule = rules.data?.find(({ settings }) => settings.name === name);
  const isOld = state.tooOldFor.includes('rules');

  if (!alert || !events.data || !(rules.data || rules.failed || isOld || !online)) {
    return (
      <>
        <Head title={capital(clean(name))} isFirst={isFirst} />
        {events.failed ? (
          <Failed text={said(events.failed)} onRetry={events.reload} />
        ) : events.data && !alert ? (
          <Nothing>This alert is not recorded any more.</Nothing>
        ) : online ? (
          <Waiting />
        ) : (
          <Nothing>Shows when the machine is back.</Nothing>
        )}
      </>
    );
  }

  const what = watched(rule);
  const isValue = !!what && !testsOf(rule!.settings.when)!.state && !!metricOf(what);
  const { thing, what: word } = words(alert);
  // All that fire about this thing together: it fires since the first of them, as its row says.
  const firing = alert.to === null ? state.alerts.filter((one) => one.rule === alert.rule && thingKey(one) === thingKey(alert)) : [];
  const first = firing.length ? Math.min(...firing.map((one) => one.since)) : alert.from;
  const lasted = { name: alert.to === null ? 'Firing for' : 'Lasted', value: span((alert.to ?? now) - first) };
  const when = (
    <p className="quiet">
      {capital(alert.severity)}, {alert.to === null ? since(first, now) : `${stamp(alert.from, now)} to ${stamp(alert.to, now)}`}
    </p>
  );
  // On "Past", of the time that the page shows. Everywhere else, all that was read.
  const shownRange = isPast ? pastRange(range) : null;
  const days = shownRange ? DAYS[shownRange] : null;
  const times = days ? all.filter(({ from }) => from >= now - days * DAY || from === alert.from) : all;
  const inWords = days
    ? `in the ${RANGES[shownRange!].words}`
    : new Date(all.at(-1)!.from).getFullYear() === new Date(now).getFullYear()
      ? `in ${new Date(now).getFullYear()}`
      : null;
  const isService = (what ? what.startsWith('service ') : alert.message.startsWith('Service ')) && !!alert.subject;

  return (
    <>
      <Head
        title={thing}
        // A value stands below with its number, so the rule says what is wrong.
        second={isValue || !word ? capital(clean(alert.rule)) : word}
        severity={alert.severity}
        isFirst={isFirst}
      />
      <div className="alerts-facts">
        {isValue ? (
          <Value key={`${thingKey(alert)} ${alert.from}`} alert={alert} rule={rule!} lasted={lasted}>
            {when}
          </Value>
        ) : (
          <>
            <Figures figures={[lasted]} />
            {when}
          </>
        )}
      </div>
      {isService ? <SaidThen alert={alert} /> : null}
      <Onward alert={alert} rule={rule} />
      {times.length > 1 ? <Times key={thingKey(alert)} alert={alert} all={times} words={inWords} /> : null}
      <RuleSays rule={rule} name={name} />
      {rule ? <MessageTo alert={alert} rule={rule} events={events.data} /> : null}
      <Silence alert={alert} rule={rule} />
    </>
  );
}

export default function One() {
  const { rule = '', subject = '', since: at = 0 } = useSearch({ strict: false }) as { rule?: string; subject?: string; since?: number };
  return <AlertDetail key={`${rule}\n${subject && thingKey({ subject, message: '' })}`} rule={rule} subject={subject} at={at} />;
}
