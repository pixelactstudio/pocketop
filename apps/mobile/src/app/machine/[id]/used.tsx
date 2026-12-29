// What used the most in a stretch of time, by app, user, service, container or address.
import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { GroupBy, UsageTotal } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { cpuHours, dates, share, size } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { PAST_SPANS, shifted, windowOf, type PastSpan } from '@pocketop/client/past.ts';
import { shortService } from '@pocketop/client/running.ts';

import { numberOf } from '@/lib/links';
import { OptionRow } from '@/ui/alerts';
import { Chip, Chips, IconButton, Segments } from '@/ui/button';
import { Stage } from '@/ui/fold';
import type { IconName } from '@/ui/icon';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { Headline } from '@/ui/stage';
import { LAYERS, space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { BarRow, PartsBar, ShareRow } from '@/ui/values';
import { Says } from '@/ui/waiting';

const MEASURES = ['CPU time', 'Memory', 'Disk', 'Data'] as const;
type Measure = (typeof MEASURES)[number];

const AMOUNT: Record<Measure, (total: UsageTotal) => number> = {
  'CPU time': (total) => total.cpuMs,
  Memory: (total) => total.memoryAverage,
  Disk: (total) => total.readBytes + total.writtenBytes,
  Data: (total) => total.downBytes + total.upBytes,
};

const BY: Record<GroupBy, { name: string; icon: IconName }> = {
  app: { name: 'App', icon: 'app' },
  user: { name: 'User', icon: 'user' },
  service: { name: 'Service', icon: 'service' },
  container: { name: 'Container', icon: 'container' },
  remote: { name: 'Address', icon: 'ports' },
};
const GROUPS = Object.keys(BY) as GroupBy[];

/** Shown before "All" was tapped. */
const FIRST = 9;
/** More is not read by anyone, and each is a row. */
const MOST = 200;

export default function Used() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const params = useLocalSearchParams<{ by?: string; span?: string; time?: string }>();
  const now = useNow();
  const [span, setSpan] = useState<PastSpan>(PAST_SPANS.find((one) => one === params.span) ?? 'Day');
  const [end, setEnd] = useState(() => {
    const time = numberOf(params.time);
    // A time that is as good as now follows the present.
    return time !== null && time < now - 600_000 ? time : null;
  });
  const [by, setBy] = useState<GroupBy>(GROUPS.find((one) => one === params.by) ?? 'app');
  const [measure, setMeasure] = useState<Measure>(by === 'remote' ? 'Data' : 'CPU time');
  const [picking, setPicking] = useState(false);
  const [all, setAll] = useState(false);

  const turn = end === null ? Math.floor(now / 300_000) : 0;
  const key = `${by} ${span} ${end}`;
  const { data, error, reload } = useAnswer(`used ${key} ${turn}`, frame.status === 'online', async () => {
    const range = windowOf(span, end, Date.now());
    const totals = by === 'app' ? await connection.usage(range) : await connection.usageBy(range, by);
    let names = new Map<string, string>();
    if (by === 'remote' && !connection.state.tooOldFor.includes('names')) {
      const most = [...totals].sort((a, b) => AMOUNT.Data(b) - AMOUNT.Data(a)).slice(0, MOST);
      names = await connection.names(most.map(({ name }) => name)).catch(() => names);
    }
    return { key, range, totals, names };
  });
  const found = data?.key === key ? data : null;

  const amount = AMOUNT[measure];
  const words = measure === 'CPU time' ? cpuHours : size;
  const list = [...(found?.totals ?? [])].filter((one) => amount(one) > 0).sort((a, b) => amount(b) - amount(a));
  const total = sum(list, amount);
  const range = found?.range ?? windowOf(span, end, now);

  const pickBy = (next: GroupBy) => {
    setBy(next);
    setAll(false);
    setPicking(false);
    // Only data is known by address.
    if (next === 'remote') setMeasure('Data');
  };

  return (
    <MachinePage title="What used the most" state={frame}>
      <Stage>
        <View style={styles.spans}>
          <Segments
            label="Span"
            options={PAST_SPANS}
            value={span}
            onChange={(next) => {
              setSpan(next);
              setEnd(null);
            }}
          />
        </View>
        <Headline
          name={measure}
          value={found ? words(total) : '–'}
          below={span === 'Day' && end === null ? 'The last 24 hours' : dates(range.from, range.to)}
        >
          <View style={styles.arrows}>
            <IconButton icon="earlier" label={`One ${span.toLowerCase()} earlier`} onPress={() => setEnd(shifted(span, end, -1, Date.now()))} />
            <IconButton icon="next" label={`One ${span.toLowerCase()} later`} off={end === null} onPress={() => setEnd(shifted(span, end, 1, Date.now()))} />
          </View>
        </Headline>
        {total > 0 ? <PartsBar parts={list.slice(0, 5).map(amount)} whole={total} /> : null}
        <Chips
          label="What is counted"
          options={MEASURES}
          value={measure}
          onChange={(next) => {
            setMeasure(next);
            // Only data is known by address, so another measure goes back to the apps.
            if (by === 'remote' && next !== 'Data') pickBy('app');
          }}
          end={<Chip label={BY[by].name} more onPress={() => setPicking(true)} />}
        />
      </Stage>
      <Sheet>
        <View>
          <SectionTitle
            title={`By ${BY[by].name.toLowerCase()}`}
            link={!all && list.length > FIRST ? { label: `All ${list.length}`, onPress: () => setAll(true) } : undefined}
          />
          {!found ? (
            error ? (
              <Says text={cleanText(error, 300)} onRetry={reload} />
            ) : (
              [0, 1, 2, 3].map((row) => <WaitingRow key={row} />)
            )
          ) : list.length === 0 ? (
            <Says text="Nothing was recorded in this time." />
          ) : (
            list
              .slice(0, all ? MOST : FIRST)
              .map((one, place) => (
                <Total
                  key={one.name}
                  by={by}
                  total={one}
                  shown={found.names.get(one.name) ?? one.name}
                  value={words(amount(one))}
                  part={share((amount(one) / total) * 100)}
                  share={amount(one) / amount(list[0]!)}
                  place={place}
                  span={span}
                  time={Math.round(range.to)}
                />
              ))
          )}
        </View>
      </Sheet>
      <SheetOverPage visible={picking} title="By" onClose={() => setPicking(false)}>
        {GROUPS.map((group) => (
          <OptionRow
            key={group}
            title={BY[group].name}
            second={group === 'remote' ? 'Only for data' : undefined}
            chosen={group === by}
            onPress={() => pickBy(group)}
          />
        ))}
      </SheetOverPage>
    </MachinePage>
  );
}

/** One of them, with its share. It opens what there is a page for. */
function Total({
  by,
  total,
  shown,
  value,
  part,
  share: width,
  place,
  span,
  time,
}: {
  by: GroupBy;
  total: UsageTotal;
  shown: string;
  value: string;
  part: string;
  share: number;
  place: number;
  span: PastSpan;
  time: number;
}) {
  const open = useOpenPage();
  const color = LAYERS[Math.min(place, LAYERS.length - 1)]!;
  if (by === 'remote') {
    return (
      <BarRow
        title={clean(shown)}
        value={value}
        share={width}
        swatch={color}
        color={color}
        note={`${size(total.downBytes)} received`}
        note2={`${size(total.upBytes)} sent`}
      />
    );
  }
  const { name } = total;
  const onPress =
    by === 'app'
      ? () => open('app', { name, span, time: String(time) })
      : by === 'service'
        ? () => open('service', { name })
        : by === 'container'
          ? () => open('container', { name })
          : undefined;
  return (
    <ShareRow
      name={by === 'service' ? shortService(name) : name}
      kind={by === 'app' ? 'program' : by}
      title={clean(by === 'service' ? shortService(name) : name)}
      part={part}
      value={value}
      share={width}
      color={color}
      onPress={onPress}
    />
  );
}

const styles = StyleSheet.create({
  spans: { paddingHorizontal: space.margin, paddingTop: space.inner },
  arrows: { flexDirection: 'row', alignSelf: 'center' },
});
