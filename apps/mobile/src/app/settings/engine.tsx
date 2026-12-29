// The engine room: how fast the machines answer, and what went over the network for them. Opened by
// seven taps on the version in the settings. All of it stays on the phone.
import { useIsFocused, useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { plural, size, when } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { STARTED, useMachines, type Entry } from '@/machines';
import { TopBar } from '@/ui/bars';
import { Chips } from '@/ui/button';
import { useStatus } from '@/ui/glance';
import { LiveGraph, type Sample } from '@/ui/graphs/live';
import { useNow } from '@/ui/now';
import { Page } from '@/ui/page';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, SmallFigure } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { Says } from '@/ui/waiting';

const SECOND = 1000;
/** As many as the graph shows. */
const KEPT = 64;

const milliseconds = (value: number): string => value.toFixed(value < 10 ? 1 : 0);

export default function EngineRoom() {
  const router = useRouter();
  const entries = useMachines();
  const [id, setId] = useState<string | null>(null);
  const chosen = entries.find(({ machine }) => machine.fingerprint === id) ?? entries[0];
  return (
    <Page top={<TopBar title="Engine room" onBack={() => router.back()} />}>
      {chosen ? (
        <>
          {entries.length > 1 ? (
            <Chips
              label="Machine"
              options={entries.map(({ machine }) => machine.fingerprint)}
              names={Object.fromEntries(entries.map(({ machine }) => [machine.fingerprint, clean(machine.name)]))}
              value={chosen.machine.fingerprint}
              onChange={setId}
              top={4}
              bottom={12}
            />
          ) : null}
          <Answers key={chosen.machine.fingerprint} entry={chosen} />
          <Counted key={`counted ${chosen.machine.fingerprint}`} chosen={chosen} entries={entries} />
        </>
      ) : (
        <Sheet style={{ flexGrow: 1 }}>
          <Says text="No machine is paired, so nothing runs here." />
        </Sheet>
      )}
    </Page>
  );
}

/** Asks the machine something small once a second, and measures how long the answer takes. */
function Answers({ entry: { machine, connection } }: { entry: Entry }) {
  const focused = useIsFocused();
  const online = useStatus(connection) === 'online';
  const [samples, setSamples] = useState<Sample[]>([]);
  useEffect(() => {
    if (!focused || !online) return;
    let over = false;
    let timer: ReturnType<typeof setTimeout>;
    const ask = async () => {
      const start = performance.now();
      try {
        await connection.firing();
        const took = performance.now() - start;
        if (!over) setSamples((before) => [...before.slice(1 - KEPT), { time: Date.now(), values: [took] }]);
      } catch {
        // It was lost or took too long. The next one follows, or the page says that it is offline.
      }
      if (!over) timer = setTimeout(ask, SECOND);
    };
    ask();
    return () => {
      over = true;
      clearTimeout(timer);
    };
  }, [focused, online, connection]);

  const values = samples.map(({ values: [value] }) => value!);
  const last = values.at(-1);
  const slowest = Math.max(1, ...values);
  const top = niceTop(slowest * 1.2, 10);
  const name = clean(machine.name);
  return (
    <Groups>
      <View>
        <Headline
          value={last === undefined ? '–' : milliseconds(last)}
          unit="ms"
          below={online ? `for an answer from ${name}` : `${name} does not answer`}
          old={!online}
        >
          {values.length > 0 ? <SmallFigure value={`${milliseconds(slowest)} ms`} label="slowest" /> : null}
        </Headline>
        <LiveGraph
          samples={samples}
          top={top}
          old={!online}
          times={online ? undefined : ['', '', '']}
          scale={{ upper: `${top} ms`, middle: `${top / 2} ms` }}
          label={`Time for an answer over the last minute, at most ${milliseconds(slowest)} milliseconds`}
        />
      </View>
    </Groups>
  );
}

/** A copy, as the counters change without telling anybody. */
const read = (chosen: Entry, entries: readonly Entry[]) => ({
  own: { ...chosen.connection.used },
  all: sum([...entries], ({ connection: { used } }) => used.received + used.sent),
});

function Counted({ chosen, entries }: { chosen: Entry; entries: readonly Entry[] }) {
  const now = useNow();
  const focused = useIsFocused();
  const online = useStatus(chosen.connection) === 'online';
  const [{ own, all }, setCounted] = useState(() => read(chosen, entries));
  useEffect(() => {
    if (!focused) return;
    const timer = setInterval(() => setCounted(read(chosen, entries)), SECOND);
    return () => clearInterval(timer);
  }, [focused, chosen, entries]);
  return (
    <Sheet>
      <View>
        <SectionTitle title="Connection" />
        <FactRow name="Connected since" value={online && own.since > 0 ? when(own.since, now) : 'Not now'} />
        <FactRow name="Connected again" value={own.again > 0 ? plural(own.again, 'time') : 'Never'} />
        <FactRow name="Received" value={size(own.received)} />
        <FactRow name="Sent" value={size(own.sent)} />
      </View>
      <View>
        <SectionTitle title="All machines" />
        <FactRow name="Data used" value={size(all)} />
        <Text kind="paragraph" color="textQuiet" style={{ paddingHorizontal: space.margin, paddingTop: space.sign }}>
          {`Counted since ${when(STARTED, now)}, while the app is open. Nothing here leaves the phone.`}
        </Text>
      </View>
    </Sheet>
  );
}
