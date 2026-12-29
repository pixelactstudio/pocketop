// Past alerts, those of one rule about one thing as one row. With a rule and a thing in the address,
// every time that this one fired.
import { firedParts } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { PastAlert } from '@pocketop/client/events.ts';
import { count, span } from '@pocketop/client/format.ts';
import { capital, repeated, saidOf, thingKey, timesText } from '@pocketop/client/said.ts';
import { useNavigate, useSearch } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import type { Range } from '../graph.ts';
import { RANGES } from '../graph.ts';
import { Icon } from '../parts.tsx';
import { Ranges } from '../parts/controls.tsx';
import { Band } from '../parts/graph.tsx';
import { PageHead, Section } from '../parts/page.tsx';
import { Fold, LinkItem } from '../parts/rows.tsx';
import { Failed, Nothing, Waiting } from '../parts/states.tsx';
import { MOST_EVENTS, said, usePast } from './data.ts';
import { alertSearch, GroupRow, Sign, stamp } from './view.tsx';
import './alerts.css';

const DAY = 86_400_000;
const DAYS: Partial<Record<Range, number>> = { '7d': 7, '30d': 30, '1y': 365 };

function Strip({ alerts, days }: { alerts: PastAlert[]; days: number }) {
  const { now } = useScreen();
  const range = { from: now - days * DAY, to: now };
  // What only informs is not red.
  const loud = alerts.filter(({ severity }) => severity !== 'info');
  const parts = firedParts(loud.length ? loud : alerts, range)
    .filter(({ state }) => state === 'failed')
    .map((part) => (loud.length ? part : { ...part, state: 'running' as const }));
  return (
    <div className="alerts-strip">
      <Band
        range={range}
        parts={parts}
        bad={alerts.some(({ severity }) => severity === 'critical') ? 'critical' : 'warning'}
        label={`${alerts.length === 1 ? 'One alert' : `${count(alerts.length)} alerts`} in the time shown`}
      />
    </div>
  );
}

/** Every time that one rule fired for one thing. */
function Times({ alerts, words }: { alerts: PastAlert[]; words: string }) {
  const { machine, now } = useScreen();
  const [latest] = alerts;
  return (
    <Section title={timesText(latest!.message, alerts.length)} aside={<span className="quiet">In the {words}</span>}>
      <Fold items={alerts} keyOf={(one) => `${one.subject} ${one.from}`} first={50}>
        {(one) => (
          <LinkItem
            to="/machines/$id/alerts"
            params={{ id: machine.id }}
            search={alertSearch(one)}
            mark={
              <span className="circle">
                <Sign severity={one.severity} />
              </span>
            }
            name={stamp(one.from, now)}
            second={one.to === null ? 'Fires' : `Lasted ${span(one.to - one.from)}`}
            value={<Icon name="next" size={16} />}
          />
        )}
      </Fold>
    </Section>
  );
}

export default function Past() {
  const { machine, online } = useScreen();
  const search = useSearch({ strict: false }) as { rule?: string; thing?: string; range?: string };
  const navigate = useNavigate();
  const range = (DAYS[search.range as Range] ? search.range : '30d') as Range;
  const days = DAYS[range]!;
  const { events, past } = usePast(days);
  const isOne = !!(search.rule && search.thing);
  const alerts = isOne ? past?.filter((one) => one.rule === search.rule && thingKey(one) === search.thing) : past;
  const words = RANGES[range].words;

  return (
    <div className="sheet page">
      <PageHead
        title={isOne ? capital(clean(search.rule!)) : 'Past alerts'}
        second={isOne ? cleanText(alerts?.[0] ? saidOf(alerts[0].message).thing : search.thing!, 200) : undefined}
        back={
          isOne
            ? { to: '/machines/$id/alerts/past', params: { id: machine.id }, search: { range: search.range } }
            : undefined
        }
        actions={
          <Ranges
            ranges={['7d', '30d', '1y']}
            value={range}
            onChange={(next) =>
              void navigate({
                to: '/machines/$id/alerts/past',
                params: { id: machine.id },
                search: { ...search, range: next },
                replace: true,
              })
            }
          />
        }
      />
      {alerts?.length ? (
        <>
          <Strip alerts={alerts} days={days} />
          {isOne ? (
            <Times alerts={alerts} words={words} />
          ) : (
            <Fold items={repeated(alerts)} keyOf={([one]) => `${one.rule} ${thingKey(one)}`} first={30}>
              {(group) => <GroupRow group={group} range={search.range} />}
            </Fold>
          )}
          {(events.data?.length ?? 0) >= MOST_EVENTS ? (
            <p className="quiet">This time has more alerts than are read at once: the oldest are missing.</p>
          ) : null}
        </>
      ) : events.failed ? (
        <Failed text={said(events.failed)} onRetry={events.reload} />
      ) : alerts ? (
        <Nothing>No alert in the {words}.</Nothing>
      ) : online ? (
        <Waiting />
      ) : (
        <Nothing>Shows when the machine is back.</Nothing>
      )}
    </div>
  );
}
