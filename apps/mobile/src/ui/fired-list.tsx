// Alerts as rows, with the same thing in one row however often it came back, and one strip that says
// when they fired.
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { PastAlert } from '@pocketop/client/events.ts';
import { span, when } from '@pocketop/client/format.ts';
import { capital, saidOf, thingKey, timesText } from '@pocketop/client/said.ts';

import { FiredStrip } from './alert-stage.tsx';
import { useNow } from './now.ts';
import { useOpenPage } from './program-rows.tsx';
import { FactRow, ListRow, SIGNS } from './rows.tsx';

export const RANK = { critical: 2, warning: 1, info: 0 };

/** Opens an alert, or the page of all its times. */
export function useOpenAlerts() {
  const open = useOpenPage();
  return ([first, ...others]: readonly PastAlert[]) => {
    const { rule, subject, from } = first!;
    if (others.length === 0) open('alert', { rule, subject, since: String(from) });
    else open('repeated', { rule, subject: thingKey(first!) });
  };
}

/** One row for each thing. The newest alert of each stands first in its group. */
export function AlertRows({ groups }: { groups: readonly (readonly [PastAlert, ...PastAlert[]])[] }) {
  const now = useNow();
  const open = useOpenAlerts();
  return groups.map((group) => {
    const [last] = group;
    const times = group.length;
    const message = cleanText(last.message, 200);
    const said = saidOf(message);
    const what = said.what || capital(clean(last.rule));
    const firing = last.to === null;
    const since = Math.min(...group.map(({ from }) => from));
    const { icon, color } = SIGNS[last.severity];
    return (
      <ListRow
        key={`${last.rule} ${last.subject} ${last.from}`}
        icon={icon}
        iconColor={color}
        title={said.thing}
        second={firing ? (times > 1 ? timesText(message, times) : what) : `${what}, ${times > 1 ? 'last ' : ''}${when(last.from, now)}`}
        value={firing ? when(since, now) : times > 1 ? `${times} times` : span(last.to! - last.from)}
        onPress={() => open(group)}
      />
    );
  });
}

/** Each time that one thing came back: when, and for how long. */
export function TimeRows({ alerts }: { alerts: readonly PastAlert[] }) {
  const now = useNow();
  const open = useOpenAlerts();
  return alerts.map((alert) => (
    <FactRow
      key={`${alert.subject} ${alert.from}`}
      name={when(alert.from, now)}
      value={alert.to === null ? 'firing' : span(alert.to - alert.from)}
      onPress={() => open([alert])}
    />
  ));
}

/** When any of them fired, from edge to edge on the sheet. */
export function WhenFired({ alerts, range, axis }: { alerts: readonly PastAlert[]; range: { from: number; to: number }; axis: 'Week' | 'Year' }) {
  const worst = alerts.reduce<PastAlert['severity']>((worst, { severity }) => (RANK[severity] > RANK[worst] ? severity : worst), 'info');
  return <FiredStrip range={range} fired={alerts} severity={worst} word={null} axis={axis} keys={false} height={8} ground="sheet" />;
}

