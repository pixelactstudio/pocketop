// What fires now, one row for each thing of one rule, with its details beside it. Below, how near
// every rule is to firing.
import { lastAlertText, RANK } from '@pocketop/client/alerting.ts';
import { since } from '@pocketop/client/format.ts';
import { isIgnored } from '@pocketop/client/ignored.ts';
import { capital, repeated, thingKey } from '@pocketop/client/said.ts';
import { clean } from '@pocketop/client/check.ts';
import type { Alert } from '@pocketop/protocol';
import { useSearch } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { ListDetail, useIsWide } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import { Failed, Nothing, TooOld, Waiting } from '../parts/states.tsx';
import { said, usePast, useRules } from './data.ts';
import { Health, Nearest } from './health.tsx';
import { useIgnored } from './ignored.ts';
import { AlertsNav } from './nav.tsx';
import { AlertDetail } from './one.tsx';
import { AlertRow, keyOf } from './view.tsx';
import './alerts.css';

const asPast = ({ since, ...alert }: Alert) => ({ ...alert, from: since, to: null });

export default function Now() {
  const { machine, state, online, old, now } = useScreen();
  const rules = useRules();
  const { events } = usePast(30);
  const ignored = useIgnored();
  const chosen = useSearch({ strict: false }) as { rule?: string; subject?: string };
  const isWide = useIsWide();
  const isOld = state.tooOldFor.includes('rules');

  // What is not ignored first, the worst of them, and of two the newer one.
  const loud = (one: Alert) => !isIgnored(ignored, { ...one, machine: machine.id }, now);
  const groups = repeated(
    [...state.alerts].sort((a, b) => Number(loud(b)) - Number(loud(a)) || RANK[b.severity] - RANK[a.severity] || b.since - a.since),
  );
  // While nothing is chosen, the first one stands beside the list. It stays while it fires, so that
  // nothing changes under the pointer.
  const [pinned, setPinned] = useState('');
  const first = groups.find(([one]) => keyOf(one) === pinned) ?? groups[0];
  if (first && keyOf(first[0]) !== pinned) setPinned(keyOf(first[0]));
  const isCurrent = ([one]: (typeof groups)[number]) =>
    chosen.rule
      ? chosen.rule === one.rule && thingKey({ subject: chosen.subject ?? '', message: one.message }) === thingKey(one)
      : isWide && first !== undefined && keyOf(one) === keyOf(first[0]);

  const last = events.data?.find(({ kind }) => kind === 'alertFiring');
  // An agent that answers neither may have alerts that nobody hears of.
  const unknown = online && events.failed && rules.failed;

  return (
    <ListDetail
      back={{ to: '/machines/$id/alerts', params: { id: machine.id }, search: {} }}
      first={
        first ? (
          <AlertDetail key={keyOf(first[0])} rule={first[0].rule} subject={first[0].subject} at={first[0].since} isFirst />
        ) : undefined
      }
    >
      <div className={old ? 'page is-old' : 'page'}>
        <AlertsNav at="now" />
        {groups.length ? (
          <Section title={online ? 'Firing now' : 'Firing when it was last there'}>
            <ul className="items">
              {groups.map((group) => {
                const [one] = group;
                const rule = capital(clean(one.rule));
                return (
                  <li key={keyOf(one)}>
                    <AlertRow
                      alert={asPast(one)}
                      second={group.length > 1 ? `${rule}, ${group.length} times` : rule}
                      value={loud(one) ? since(Math.min(...group.map((alert) => alert.since)), now) : 'Ignored'}
                      isCurrent={isCurrent(group)}
                    />
                  </li>
                );
              })}
            </ul>
          </Section>
        ) : (
          <div className="alerts-calm">
            <h2>{!online ? 'No alert when it was last there' : unknown ? 'Alerts are not known' : 'No alert'}</h2>
            <p className="quiet">
              {unknown ? said(unknown) : last ? lastAlertText(last, now) : events.data ? 'There was none in the last 30 days.' : ' '}
            </p>
          </div>
        )}
        {isOld ? (
          <TooOld says="Alert rules and receivers can be seen and changed here with a newer version." />
        ) : rules.data ? (
          <>
            {groups.length ? null : <Nearest rules={rules.data} />}
            <Health rules={rules.data} groups={groups} />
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
      </div>
    </ListDetail>
  );
}
