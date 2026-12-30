// Past alerts: when they fired, and those of one rule about one thing as one row, with the details
// of the latest beside it. And what this browser ignores, to bring it back.
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { PastAlert } from '@pocketop/client/events.ts';
import { count, span } from '@pocketop/client/format.ts';
import { capital, repeated, saidOf, thingKey } from '@pocketop/client/said.ts';
import { Navigate, useNavigate, useSearch } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { RANGES } from '../graph.ts';
import { Ranges } from '../parts/controls.tsx';
import { ListDetail, useIsWide } from '../parts/detail.tsx';
import { Marks } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Fold } from '../parts/rows.tsx';
import { Failed, Nothing, Waiting } from '../parts/states.tsx';
import { MOST_EVENTS, said, usePast } from './data.ts';
import { bringBack, ignoredOf, useIgnored } from './ignored.ts';
import { AlertsNav } from './nav.tsx';
import { AlertDetail } from './one.tsx';
import { AlertRow, DAYS, keyOf, pastRange, stamp, useAlertLink } from './view.tsx';
import './alerts.css';

const DAY = 86_400_000;

function Row({ group, isCurrent }: { group: readonly [PastAlert, ...PastAlert[]]; isCurrent: boolean }) {
  const { now } = useScreen();
  const [one] = group;
  const detail = group.length > 1 ? `${group.length} times` : one.to === null ? 'fires' : `lasted ${span(one.to - one.from)}`;
  return <AlertRow alert={one} second={`${capital(clean(one.rule))}, ${detail}`} value={stamp(one.from, now)} isCurrent={isCurrent} />;
}

function IgnoredList() {
  const { machine } = useScreen();
  const ignored = ignoredOf(useIgnored(), machine.id);
  if (!ignored.length) return null;
  return (
    <Section title="Ignored in this browser">
      <p className="quiet">They still fire, and receivers still get their messages.</p>
      <ul className="items">
        {ignored.map((one) => (
          <li key={`${one.rule} ${one.subject}`} className="item">
            <span className="words">
              <span className="title">{cleanText(saidOf(one.message).line, 200)}</span>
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

export default function Past() {
  const { machine, online, old, now } = useScreen();
  const search = useSearch({ strict: false }) as { rule?: string; subject?: string; thing?: string; range?: string };
  const navigate = useNavigate();
  const link = useAlertLink();
  const isWide = useIsWide();
  const range = pastRange(search.range);
  const days = DAYS[range]!;
  const { events, past } = usePast(days);
  const words = RANGES[range].words;
  const groups = past ? repeated(past) : [];
  const first = groups[0]?.[0];

  // An address from before, of all times of one thing: they are in the details of the latest now.
  if (search.thing) {
    const one = past?.find((alert) => alert.rule === search.rule && thingKey(alert) === search.thing);
    if (one) return <Navigate {...link(one)} replace />;
  }

  return (
    <ListDetail
      back={{ to: '/machines/$id/alerts/past', params: { id: machine.id }, search: { range: search.range } }}
      first={
        first ? <AlertDetail key={keyOf(first)} rule={first.rule} subject={first.subject} at={first.from} isFirst /> : undefined
      }
    >
      <div className={old ? 'page is-old' : 'page'}>
        <AlertsNav at="past" />
        <Section
          title={capital(words)}
          aside={
            <Ranges
              ranges={['7d', '30d', '1y']}
              value={range}
              onChange={(next) =>
                void navigate({ to: '/machines/$id/alerts/past', params: { id: machine.id }, search: { range: next }, replace: true })
              }
            />
          }
        >
          {past?.length ? (
            <>
              <Marks
                range={{ from: now - days * DAY, to: now }}
                marks={past}
                label={`${past.length === 1 ? 'One alert' : `${count(past.length)} alerts`} in the ${words}`}
              />
              <Fold items={groups} keyOf={([one]) => keyOf(one)} first={30}>
                {(group) => (
                  <Row
                    group={group}
                    isCurrent={
                      search.rule
                        ? search.rule === group[0].rule &&
                          thingKey({ subject: search.subject ?? '', message: group[0].message }) === thingKey(group[0])
                        : isWide && keyOf(group[0]) === keyOf(first!)
                    }
                  />
                )}
              </Fold>
              {(events.data?.length ?? 0) >= MOST_EVENTS ? (
                <p className="quiet">This time has more alerts than are read at once: the oldest are missing.</p>
              ) : null}
            </>
          ) : events.failed ? (
            <Failed text={said(events.failed)} onRetry={events.reload} />
          ) : past ? (
            <Nothing>No alert in the {words}.</Nothing>
          ) : online ? (
            <Waiting />
          ) : (
            <Nothing>Shows when the machine is back.</Nothing>
          )}
        </Section>
        <IgnoredList />
      </div>
    </ListDetail>
  );
}
