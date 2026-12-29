// What the lists of alerts and the details of one share: its sign, its words, its time and its
// address.
import { cleanText } from '@pocketop/client/check.ts';
import type { PastAlert } from '@pocketop/client/events.ts';
import { clock, dateAndYear, day, midnight } from '@pocketop/client/format.ts';
import { capital, saidOf, thingKey } from '@pocketop/client/said.ts';
import { presentText } from '@pocketop/client/watching.ts';
import { useLocation, useSearch } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import type { Range } from '../graph.ts';
import { Icon } from '../parts.tsx';
import { useOpenDetail } from '../parts/detail.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { useScale } from '../prefs.ts';
import { useRules } from './data.ts';

/** The times that "Past" can show, and how far back each goes. */
export const DAYS: Partial<Record<Range, number>> = { '7d': 7, '30d': 30, '1y': 365 };
export const pastRange = (range: string | undefined): Range => (DAYS[range as Range] ? (range as Range) : '30d');

/** The address of one alert. */
export const alertSearch = ({ rule, subject, from }: PastAlert) => ({ rule, subject: subject || undefined, since: from });

/** One rule about one thing, the same for each run of a service. */
export const keyOf = (one: Pick<PastAlert, 'rule' | 'subject' | 'message'>) => `${one.rule}\n${thingKey(one)}`;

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

/** `Disk /backup: 95% used`, with the value as it is now. */
export function useSaid() {
  const { state } = useScreen();
  const scale = useScale();
  const rules = useRules().data;
  // As it is: it may begin with the name of a service or a file.
  return (alert: PastAlert) =>
    saidOf(
      cleanText(
        alert.to === null
          ? presentText(alert, rules?.find(({ settings }) => settings.name === alert.rule), state.live, scale)
          : alert.message,
        200,
      ),
    );
}

/** The link to the details of an alert, on the page that is open: what fires now, or the past. */
export function useAlertLink() {
  const { machine } = useScreen();
  const open = useOpenDetail();
  const isPast = useLocation({ select: (location) => location.pathname.includes('/alerts/past') });
  const { range } = useSearch({ strict: false }) as { range?: string };
  return (alert: PastAlert) => ({
    ...open,
    ...(isPast
      ? ({ to: '/machines/$id/alerts/past/one', params: { id: machine.id }, search: { ...alertSearch(alert), range } } as const)
      : ({ to: '/machines/$id/alerts/one', params: { id: machine.id }, search: alertSearch(alert) } as const)),
  });
}

/** One row of a list: the alerts of one rule about one thing, which opens the latest of them. */
export function AlertRow({ alert, second, value, isCurrent }: { alert: PastAlert; second: string; value: string; isCurrent: boolean }) {
  const link = useAlertLink();
  const said = useSaid();
  return (
    <LinkItem
      {...link(alert)}
      aria-current={isCurrent ? 'true' : undefined}
      mark={
        <span className="circle">
          <Sign severity={alert.severity} />
        </span>
      }
      name={said(alert).line}
      second={second}
      value={<span className="quiet">{value}</span>}
    />
  );
}
