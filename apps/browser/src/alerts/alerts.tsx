// The tab Alerts: what fires now with its reason, or how near each rule is to firing. With a rule in
// the address, the page of one alert of it.
import { findAlert, firedParts, lastAlertText, onOffText, RANK, together } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { pastAlerts, type PastAlert } from '@pocketop/client/events.ts';
import { since } from '@pocketop/client/format.ts';
import { isIgnored } from '@pocketop/client/ignored.ts';
import { capital, repeated, saidOf, thingKey } from '@pocketop/client/said.ts';
import type { Alert, AlertRule, Event } from '@pocketop/protocol';
import { Link, useSearch } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { Icon } from '../parts.tsx';
import { Band } from '../parts/graph.tsx';
import { PageHead, Section } from '../parts/page.tsx';
import { Fold, LinkItem } from '../parts/rows.tsx';
import { Failed, Nothing, TooOld, Waiting } from '../parts/states.tsx';
import { useAsk } from '../use.ts';
import { ALERT_EVENTS, MOST_EVENTS, said, usePast, useReceivers, useRules } from './data.ts';
import { Health, Nearest } from './health.tsx';
import { bringBack, ignoredOf, useIgnored } from './ignored.ts';
import { QuietHours } from './quiet.tsx';
import { AlertFacts, AlertRow, AlertStage, Causes, GroupRow } from './view.tsx';
import './alerts.css';

const DAY = 86_400_000;

export default function Alerts() {
  const { rule, subject = '', since: at = 0 } = useSearch({ strict: false }) as { rule?: string; subject?: string; since?: number };
  return rule ? <OneAlert rule={rule} subject={subject} at={at} /> : <Overview />;
}

const asPast = ({ rule, subject, severity, message, since }: Alert): PastAlert => ({
  rule,
  subject,
  severity,
  message,
  from: since,
  to: null,
});

/** The alerts of the last week that are over, those about one thing as one row. */
function LastDays({ past }: { past: PastAlert[] }) {
  const { machine, now } = useScreen();
  const range = { from: now - 7 * DAY, to: now };
  const ended = past.filter(({ to }) => to !== null && to > range.from);
  const groups = repeated(ended);
  // What only informs is not red.
  const loud = ended.filter(({ severity }) => severity !== 'info');
  const parts = firedParts(loud.length ? loud : ended, range)
    .filter(({ state }) => state === 'failed')
    .map((part) => (loud.length ? part : { ...part, state: 'running' as const }));
  return (
    <Section
      title="Last 7 days"
      aside={
        <Link to="/machines/$id/alerts/past" params={{ id: machine.id }} className="button">
          All past alerts
        </Link>
      }
    >
      {groups.length ? (
        <>
          <div className="alerts-strip alerts-inline">
            <Band
              range={range}
              parts={parts}
              bad={ended.some(({ severity }) => severity === 'critical') ? 'critical' : 'warning'}
              label={`${ended.length === 1 ? 'One alert' : `${ended.length} alerts`} over in the last 7 days`}
            />
          </div>
          <Fold items={groups} keyOf={([one]) => `${one.rule} ${thingKey(one)}`} first={6}>
            {(group) => <GroupRow group={group} />}
          </Fold>
        </>
      ) : (
        <Nothing>No alert has ended in the last 7 days.</Nothing>
      )}
    </Section>
  );
}

function IgnoredList() {
  const { machine } = useScreen();
  const ignored = ignoredOf(useIgnored(), machine.id);
  if (!ignored.length) return null;
  return (
    <Section title="Ignored in this browser">
      <p className="quiet">They still stand here, and receivers still get their messages.</p>
      <ul className="items">
        {ignored.map((one) => (
          <li key={`${one.rule} ${one.subject}`} className="item">
            <span className="words">
              <span className="title">{capital(cleanText(saidOf(one.message).line, 200))}</span>
              <span className="second">{capital(clean(one.rule))}</span>
            </span>
            <button className="button" onClick={() => bringBack(machine.id, one)}>
              Bring back
            </button>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function SetUp({ rules }: { rules: AlertRule[] | undefined }) {
  const { machine, state } = useScreen();
  const receivers = useReceivers().data;
  const params = { id: machine.id };
  const next = <Icon name="next" size={16} />;
  return (
    <Section title="Set up">
      <ul className="items">
        <li>
          <LinkItem to="/machines/$id/alerts/rules" params={params} icon="rules" name="Alert rules" second={rules && onOffText(rules)} value={next} />
        </li>
        <li>
          <LinkItem
            to="/machines/$id/alerts/receivers"
            params={params}
            icon="receivers"
            name="Receivers"
            second={
              receivers && (receivers.length ? receivers.map(({ name }) => clean(name)).join(', ') : <span className="alerts-warn">Nobody gets a message</span>)
            }
            value={next}
          />
        </li>
        {state.tooOldFor.includes('recording') ? null : (
          <li>
            <QuietHours />
          </li>
        )}
      </ul>
    </Section>
  );
}

function Overview() {
  const { machine, state, online, now } = useScreen();
  const rules = useRules();
  const { events, past } = usePast(30);
  const ignored = useIgnored();
  const isOld = state.tooOldFor.includes('rules');

  // What is not ignored first, the worst of them, and of two the newer one.
  const loud = (one: Alert) => !isIgnored(ignored, { ...one, machine: machine.id }, now);
  const firing = [...state.alerts]
    .sort((a, b) => Number(loud(b)) - Number(loud(a)) || RANK[b.severity] - RANK[a.severity] || b.since - a.since)
    .map(asPast);
  const worst = firing[0];
  const rule = worst && rules.data?.find(({ settings }) => settings.name === worst.rule);
  const found = worst ? findAlert(past ?? [], worst.rule, worst.subject, worst.from) : null;
  const alert = found?.alert ?? worst;
  const several = worst ? together(repeated(firing), worst) : null;
  const last = events.data?.find(({ kind }) => kind === 'alertFiring');
  const hasRules = rules.data !== undefined;
  // An agent that answers neither may have alerts that nobody hears of.
  const unknown = online && events.failed && rules.failed;

  return (
    <>
      {alert && (hasRules || rules.failed || isOld || !online) ? (
        <AlertStage alert={alert} rule={rule} fired={found?.same ?? []} several={several} />
      ) : alert ? (
        <Waiting height={260} />
      ) : (
        <div className="headline alerts-calm">
          <div className="main-figure">
            <h2 className="what">{clean(machine.name)}</h2>
            <p className="state">{!online ? 'No alert when it was last there' : unknown ? 'Alerts are not known' : 'No alert'}</p>
            <p className="below">
              {unknown ? said(unknown) : last ? lastAlertText(last, now) : events.data ? 'There was none in the last 30 days.' : ' '}
            </p>
          </div>
        </div>
      )}
      <div className="sheet columns alerts-columns">
        <div className="alerts-column">
          {alert && found ? <Causes alert={alert} rule={rule} same={found.same} /> : null}
          {firing.length > 1 ? (
            <Section title="Firing now" aside={<span className="quiet">{firing.length} alerts</span>}>
              <Fold items={firing} keyOf={(one) => `${one.rule} ${one.subject}`} first={6}>
                {(one) => (
                  <AlertRow
                    alert={one}
                    value={loud(state.alerts.find((other) => other.rule === one.rule && other.subject === one.subject)!) ? since(one.from, now) : 'Ignored'}
                  />
                )}
              </Fold>
            </Section>
          ) : null}
          {isOld ? (
            <TooOld says="Alert rules and receivers can be seen and changed here with a newer version." />
          ) : rules.data ? (
            <>
              {alert ? null : <Nearest rules={rules.data} />}
              <Health rules={rules.data} />
            </>
          ) : rules.failed ? (
            <Section title="Health">
              <Failed text={said(rules.failed)} onRetry={rules.reload} />
            </Section>
          ) : online ? (
            <Section title="Health">
              <Waiting />
            </Section>
          ) : (
            <Nothing>Rules and values show when the machine is back.</Nothing>
          )}
          {past ? (
            <LastDays past={past} />
          ) : events.failed ? (
            <Section title="Last 7 days">
              <Failed text={said(events.failed)} onRetry={events.reload} />
            </Section>
          ) : null}
        </div>
        <div className="alerts-column">
          {alert ? <AlertFacts alert={alert} rule={rule} events={events.data ?? []} /> : null}
          <IgnoredList />
          {isOld ? null : <SetUp rules={rules.data} />}
        </div>
      </div>
    </>
  );
}

/** The page of one alert, firing or over. */
function OneAlert({ rule: name, subject, at }: { rule: string; subject: string; at: number }) {
  const { machine, connection, state, online } = useScreen();
  const rules = useRules();
  const events = useAsk(`alert ${name} ${subject} ${at} ${state.alerts.map(({ since }) => since).join()}`, () => {
    const to = Date.now();
    const newYear = new Date(new Date(to).getFullYear(), 0, 1).getTime();
    return connection.events({ from: Math.min(newYear, (at || to) - DAY), to }, MOST_EVENTS, ALERT_EVENTS);
  });
  const { alert, same } = findAlert(pastAlerts((events.data ?? []) as Event[], state.alerts), name, subject, at);
  const rule = rules.data?.find(({ settings }) => settings.name === name);
  const back = { to: '/machines/$id/alerts', params: { id: machine.id }, search: {} } as const;
  const head = <PageHead title={capital(clean(name))} back={back} />;

  if (!alert || !events.data) {
    return (
      <div className="sheet page">
        {head}
        {events.failed ? (
          <Failed text={said(events.failed)} onRetry={events.reload} />
        ) : events.data ? (
          <Nothing>This alert is not recorded any more.</Nothing>
        ) : online ? (
          <Waiting />
        ) : (
          <Nothing>Shows when the machine is back.</Nothing>
        )}
      </div>
    );
  }
  return (
    <>
      <div className="alerts-head">{head}</div>
      {rules.data || rules.failed || state.tooOldFor.includes('rules') || !online ? (
        <AlertStage alert={alert} rule={rule} fired={same} />
      ) : (
        <Waiting height={260} />
      )}
      <div className="sheet columns alerts-columns">
        <div className="alerts-column">
          <Causes alert={alert} rule={rule} same={same} />
        </div>
        <div className="alerts-column">
          <AlertFacts alert={alert} rule={rule} events={events.data} />
        </div>
      </div>
    </>
  );
}
