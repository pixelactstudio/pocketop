// All machines added up into one giant computer. Opened by holding the title of the list.
import { useIsFocused, useRouter } from 'expo-router';
import { useEffect, useRef, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { capacity, clockExactly, count, listed, plural, power, share, size, speed } from '@pocketop/client/format.ts';
import { percent, sum } from '@pocketop/client/live.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { isAway, layersOf, missingText, MOST_PARTS, present, whole, type Part } from '@/lib/all-machines';
import { useMachines, watchAWhile, type Entry } from '@/machines';
import { TopBar } from '@/ui/bars';
import { LiveGraph } from '@/ui/graphs/live';
import { Page } from '@/ui/page';
import { FactRow, ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, Legend } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { Says } from '@/ui/waiting';
import phone from '../../modules/pocketop-phone';

const NEEDS = { cpu: true, memory: true, disks: true, networks: true, gpus: true, busiest: true };
const SECOND = 1000;

const look = (entries: readonly Entry[]): { now: number; parts: Part[] } => ({
  now: Date.now(),
  parts: entries.map(({ machine, connection }) => ({ name: clean(machine.name), state: connection.state })),
});

export default function Giant() {
  const router = useRouter();
  const entries = useMachines();
  const focused = useIsFocused();
  const [{ now, parts }, setSeen] = useState(() => look(entries));
  const holds = useRef(false);
  // Every machine sends when it wants, so this looks at all of them once a second.
  useEffect(() => {
    if (!focused) return;
    const stops = entries.map(({ connection }) => watchAWhile(connection, NEEDS));
    const timer = setInterval(() => {
      if (!holds.current) setSeen(look(entries));
    }, SECOND);
    return () => {
      clearInterval(timer);
      stops.forEach((stop) => stop());
    };
  }, [focused, entries]);

  const there = present(parts);
  const all = whole(there);
  const layers = layersOf(there, now);
  const total = (values: readonly number[]) => sum([...values], (value) => value);
  const top = Math.max(1, Math.min(all.threads, niceTop(Math.max(1, ...layers.map(({ values }) => total(values))) * 1.1, 10)));
  const missing = missingText(parts, all.threads);
  const rest = all.parts.slice(MOST_PARTS);
  const busy = (value: number) => value.toFixed(value < 99.95 ? 1 : 0);
  return (
    <Page top={<TopBar title="All of them" onBack={() => router.back()} live={there.length > 0 ? 'live' : parts.every(isAway) ? 'offline' : 'connecting'} />}>
      {there.length === 0 ? (
        <Sheet style={styles.sheet}>
          <Says text={missing ?? 'No machine has answered yet.'} />
        </Sheet>
      ) : (
        <>
          <Groups>
            <View>
              <Headline
                name="One giant computer"
                value={count(all.threads)}
                unit={all.threads === 1 ? 'thread' : 'threads'}
                below={`${count(all.busy)} of them busy`}
              >
                <Legend
                  parts={all.parts.slice(0, MOST_PARTS).map((part) => ({ name: part.name, value: busy(part.busy) }))}
                  rest={rest.length > 0 ? { name: `${rest.length} more`, value: busy(total(rest.map((part) => part.busy))) } : undefined}
                />
              </Headline>
              <LiveGraph
                samples={layers}
                layers
                top={top}
                scale={{ upper: plural(top, 'thread') }}
                label={`Busy threads of all machines over the last minute, ${busy(all.busy)} now`}
                read={({ time, values }) => [clockExactly(time), `${busy(total(values.map(Number)))} busy`]}
                onHold={(on) => {
                  holds.current = on;
                  if (on) phone.tick().catch(console.warn);
                }}
              />
            </View>
          </Groups>
          <Sheet>
            <View>
              <ListRow
                icon="memory"
                title="Memory"
                second={`${share(percent(all.memory.used, all.memory.total))} of ${capacity(all.memory.total)}`}
                value={size(all.memory.used)}
              />
              {all.disks.count > 0 ? (
                <ListRow
                  icon="disk"
                  title="Disks"
                  second={`${share(percent(all.disks.used, all.disks.total))} of ${capacity(all.disks.total)}, ${plural(all.disks.count, 'disk')}`}
                  value={size(all.disks.used)}
                />
              ) : null}
              <ListRow icon="network" title="Network" second={`${speed(all.up)} up`} value={speed(all.down)} unit="down" />
              {all.watts === null ? null : (
                <ListRow
                  icon="power"
                  title="Power"
                  second={all.measured.length < there.length ? `${listed(all.measured)} only` : undefined}
                  value={power(all.watts)}
                />
              )}
              <ListRow icon="running" title="Processes" value={count(all.processes)} />
            </View>
            <View>
              <SectionTitle title="Made of" />
              {all.parts.map(({ name, threads, memory }, index) => (
                // Two machines can have the same name.
                <FactRow key={index} name={name} value={`${plural(threads, 'thread')}, ${capacity(memory)}`} />
              ))}
              {missing ? (
                <Text kind="paragraph" color="textQuiet" style={styles.missing}>
                  {missing}
                </Text>
              ) : null}
            </View>
          </Sheet>
        </>
      )}
    </Page>
  );
}

const styles = StyleSheet.create({
  sheet: { flexGrow: 1 },
  missing: { paddingHorizontal: space.margin, paddingTop: space.inner },
});
