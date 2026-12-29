// What happened on a machine in a week, by day, with when it happened as bars.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Event, EventKind } from '@pocketop/protocol';
import { cleanText } from '@pocketop/client/check.ts';
import { clock, count, dates, day, midnight } from '@pocketop/client/format.ts';
import { ticksOf } from '@pocketop/client/measures.ts';
import { shifted, windowOf } from '@pocketop/client/past.ts';

import { Chips, IconButton } from '@/ui/button';
import { TimeAxis } from '@/ui/graphs/frame';
import { EventLine } from '@/ui/history-summary';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { SectionTitle } from '@/ui/rows';
import { SheetList } from '@/ui/sheet-list';
import { Headline } from '@/ui/stage';
import { useTheme } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const FILTERS = ['All', 'Warnings', 'Alerts', 'Services', 'Containers', 'Ports', 'Phones', 'Pocketop'] as const;
type Filter = (typeof FILTERS)[number];

const KINDS: Partial<Record<Filter, EventKind[]>> = {
  Alerts: ['alertFiring', 'alertResolved'],
  Services: ['service'],
  Containers: ['container'],
  Ports: ['port'],
  Phones: ['device', 'action'],
  Pocketop: ['agent'],
};

const has = (filter: Filter, { kind, severity }: Event): boolean =>
  filter === 'All' || (filter === 'Warnings' ? severity !== 'info' : KINDS[filter]!.includes(kind));

/** More than this is not read by anyone. */
const MOST = 3000;
/** Three hours each in a week. */
const BARS = 56;
const HIGH = 48;

export default function Events() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const open = useOpenPage();
  const now = useNow();
  const [end, setEnd] = useState<number | null>(null);
  const [filter, setFilter] = useState<Filter>('All');
  const turn = end === null ? Math.floor(now / 60_000) : 0;
  const { data, error, reload } = useAnswer(`events ${end} ${turn}`, frame.status === 'online', async () => {
    const range = windowOf('Week', end, Date.now());
    return { end, range, events: await connection.events(range, MOST) };
  });
  const found = data?.end === end ? data : null;
  const range = found?.range ?? windowOf('Week', end, now);
  const events = found?.events ?? [];
  const shown = events.filter((event) => has(filter, event));
  const counts = Object.fromEntries(FILTERS.map((one) => [one, events.filter((event) => has(one, event)).length])) as Record<
    Filter,
    number
  >;
  // Each day has its title, then what happened on it.
  const items = shown.flatMap((event, index) => {
    const title = index === 0 || midnight(shown[index - 1]!.time) !== midnight(event.time);
    const line = { key: `${event.time} ${index}`, event };
    return title ? [{ key: `day ${midnight(event.time)}`, title: day(event.time) }, line] : [line];
  });

  const above = (
    <>
      <Headline
        name={dates(range.from, range.to)}
        value={found ? count(shown.length) : '–'}
        unit={filter === 'Warnings' ? (shown.length === 1 ? 'warning' : 'warnings') : shown.length === 1 ? 'event' : 'events'}
        onPress={() => open('history', { time: String(Math.round(range.to)) })}
      >
        <View style={styles.arrows}>
          <IconButton icon="earlier" label="One week earlier" onPress={() => setEnd(shifted('Week', end, -1, Date.now()))} />
          <IconButton icon="next" label="One week later" off={end === null} onPress={() => setEnd(shifted('Week', end, 1, Date.now()))} />
        </View>
      </Headline>
      <Bars events={events} filter={filter} from={range.from} to={range.to} />
      <Chips
        label="Which events"
        options={FILTERS.filter((one) => one === 'All' || one === filter || counts[one] > 0)}
        counts={counts}
        value={filter}
        onChange={setFilter}
        top={10}
        bottom={20}
      />
    </>
  );

  return (
    <MachinePage title="Events" state={frame} scrolls={false}>
      {!found && !error ? (
        <View style={styles.fill}>
          {above}
          <Waiting state={frame} />
        </View>
      ) : (
        <SheetList
          data={items}
          keyExtractor={(item) => item.key}
          above={above}
          empty={
            error ? (
              <Says text={cleanText(error, 300)} onRetry={reload} />
            ) : (
              <Says text={events.length === 0 ? 'Nothing happened in these days.' : 'Nothing of this kind happened.'} />
            )
          }
          renderItem={({ item }) => ('event' in item ? <EventLine event={item.event} time={clock(item.event.time)} /> : <SectionTitle title={item.title} />)}
        />
      )}
    </MachinePage>
  );
}

/** How much happened when. What is not chosen steps back. */
function Bars({ events, filter, from, to }: { events: Event[]; filter: Filter; from: number; to: number }) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const slot = (to - from) / BARS;
  const bars = Array.from({ length: BARS }, () => ({ all: 0, chosen: 0, warning: false }));
  for (const event of events) {
    const bar = bars[Math.min(BARS - 1, Math.max(0, Math.floor((event.time - from) / slot)))]!;
    bar.all++;
    if (has(filter, event)) {
      bar.chosen++;
      bar.warning ||= event.severity !== 'info';
    }
  }
  const most = Math.max(1, ...bars.map(({ all }) => all));
  const { ticks, upright = [] } = ticksOf('Week', { from, to });
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={`When the events happened, ${dates(from, to)}`}
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <View style={styles.bars}>
        {upright.map((time) => (
          <View key={time} style={[styles.day, { left: `${((time - from) / (to - from)) * 100}%`, backgroundColor: theme.line }]} />
        ))}
        {bars.map(({ all, chosen, warning }, index) => (
          <View key={index} style={styles.slot}>
            {all === 0 ? null : (
              <View
                style={[
                  styles.bar,
                  {
                    height: Math.max(6, (all / most) * HIGH),
                    backgroundColor: chosen === 0 ? theme.layerRest : warning ? theme.warningFill : theme.accent,
                  },
                ]}
              />
            )}
          </View>
        ))}
      </View>
      <TimeAxis range={{ from, to }} ticks={ticks} width={width} />
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  arrows: { flexDirection: 'row', alignSelf: 'center' },
  bars: { height: HIGH, flexDirection: 'row', alignItems: 'flex-end' },
  slot: { flex: 1, alignItems: 'center' },
  bar: { width: 3, borderRadius: 1.5 },
  day: { position: 'absolute', top: 0, bottom: 0, width: StyleSheet.hairlineWidth },
});
