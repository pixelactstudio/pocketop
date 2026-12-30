// What the tab History says about the whole stretch that it shows: what used the most, and what
// happened.
import { View } from 'react-native';
import type { Event, TimeRange } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { count, cpuHours, period, periodMs, share, when } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { EVENT_ICONS, type PastSpan } from '@pocketop/client/past.ts';

import { useAnswer, useEntry } from './machine.tsx';
import { useNow } from './now.ts';
import { useOpenPage } from './program-rows.tsx';
import { EventRow, ListRow, SectionTitle, WaitingRow } from './rows.tsx';
import { useFrame } from './use-live.ts';
import { ShareRow } from './values.tsx';
import { Says } from './waiting.tsx';

const DAY = 86_400_000;

export function UsedMost({
  id,
  range,
  span,
}: {
  /** Names the stretch. A change asks again. */
  id: string;
  range: TimeRange;
  span: PastSpan;
}) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const open = useOpenPage();
  const { data, error, reload } = useAnswer(`most ${id}`, frame.status === 'online', () => connection.usage(range));
  const apps = [...(data ?? [])].sort((a, b) => b.cpuMs - a.cpuMs).filter((app) => app.cpuMs > 0);
  const all = sum(apps, (app) => app.cpuMs);
  const time = String(Math.round(range.to));
  return (
    <View>
      <SectionTitle title="What used the most" note="CPU time" />
      {!data && !error ? <WaitingRow /> : null}
      {!data && error ? <Says text={cleanText(error, 300)} onRetry={reload} /> : null}
      {data && apps.length === 0 ? <Says text="Nothing was recorded in this time." /> : null}
      {apps.slice(0, 3).map((app) => (
        <ShareRow
          key={app.name}
          name={app.name}
          title={clean(app.name)}
          part={share((app.cpuMs / all) * 100)}
          value={cpuHours(app.cpuMs)}
          share={app.cpuMs / apps[0]!.cpuMs}
          onPress={() => open('app', { name: app.name, span, time })}
        />
      ))}
      <ListRow icon="overview" title="By memory, disk, data, user, address" onPress={() => open('used', { span, time })} />
    </View>
  );
}

/** Where an event leads. Only an alert has a page of its own. */
export function useOpenEvent() {
  const open = useOpenPage();
  return ({ kind, subject, about, time }: Event) =>
    kind === 'alertFiring' && about !== null ? () => open('alert', { rule: subject, subject: about, since: String(time) }) : undefined;
}

export function EventLine({ event, time }: { event: Event; /** Such as the clock alone below the title of its day. */ time?: string }) {
  const now = useNow();
  const opens = useOpenEvent();
  return (
    <EventRow
      severity={event.severity}
      icon={EVENT_ICONS[event.kind] ?? 'info'}
      title={cleanText(event.message, 300)}
      time={time ?? when(event.time, now)}
      onPress={opens(event)}
    />
  );
}

export function EventsPart({
  events,
  range,
  keptFor,
}: {
  /** The newest first. */
  events: Event[];
  range: TimeRange;
  /** How long events other than alerts are kept, such as `90d`. */
  keptFor: string;
}) {
  const open = useOpenPage();
  const now = useNow();
  const expired = range.to < now - (periodMs(keptFor) ?? 90 * DAY);
  return (
    <View>
      <SectionTitle
        title="Events"
        note={events.length > 0 && events.length <= 3 ? String(events.length) : undefined}
        link={events.length > 3 ? { label: `All ${count(events.length)}`, onPress: () => open('events') } : undefined}
      />
      {events.length === 0 ? (
        <Says text={expired ? `No alert. Other events are kept for ${period(keptFor)}.` : 'Nothing happened in this time.'} />
      ) : null}
      {events.slice(0, 3).map((event, index) => (
        <EventLine key={`${event.time} ${index}`} event={event} />
      ))}
    </View>
  );
}
