// Help for a machine that does not answer: what was tried, when it tries again, and what to check.
import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';
import { share, when } from '@pocketop/client/format.ts';
import { samplesOf } from '@pocketop/client/measures.ts';

import { addressOf, answerOf, checksFor, nextTry } from '../lib/offline.ts';
import { openTailscale, useTailscale } from '../tailscale.ts';
import { Button } from './button.tsx';
import { LastMinute } from './last-minute.tsx';
import { useEntry } from './machine.tsx';
import { StateWord } from './notifications.tsx';
import { useNow } from './now.ts';
import { FactRow, ListRow, SectionTitle } from './rows.tsx';
import { Sheet } from './sheet.tsx';
import { Groups } from './stage.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';

export function Offline({ state, tabs }: { state: State; /** Leaves room for the tabs that lie over it. */ tabs?: boolean }) {
  const router = useRouter();
  const { machine, connection } = useEntry();
  const now = useNow();
  const hasTailscale = useTailscale();
  const { status, problem, tried, live, recent } = state;
  const refused = status === 'refused';
  const samples = samplesOf(recent, 'cpu', (live) => (live.cpu ? [live.cpu.usage] : null));
  const name = clean(machine.name);
  return (
    <>
      <Groups>
        <StateWord
          state="off"
          word={refused ? 'Refused' : status === 'connecting' ? 'Connecting' : 'Offline'}
          second={machine.lastSeen === null ? undefined : `Last seen ${when(machine.lastSeen, now)}`}
        />
        {live.time > 0 && samples.length > 1 ? (
          <LastMinute state={state} what="CPU" format={share} samples={samples} top={100} scale={{ upper: '100%', middle: '50%' }} />
        ) : null}
      </Groups>
      <Sheet tabs={tabs} style={styles.sheet}>
        <View style={styles.action}>
          {refused ? (
            <>
              <Text kind="paragraph" color="textQuiet" accessibilityLiveRegion="polite">
                {problem}
              </Text>
              <Button label="Pair again" onPress={() => router.push('/add')} />
              <Button label="Try again" kind="quiet" onPress={() => connection.start()} />
            </>
          ) : (
            <>
              <Button label="Try now" working={status === 'connecting' && state.next === null} onPress={() => connection.start()} />
              <NextTry next={state.next} />
            </>
          )}
        </View>
        {tried.length > 0 ? (
          <View>
            <SectionTitle title="Tried just now" />
            {tried.map((one) => (
              <FactRow key={one.host} name={clean(addressOf(one))} value={answerOf(one)} />
            ))}
          </View>
        ) : null}
        {refused || tried.length === 0 ? null : (
          <View>
            <SectionTitle title="What to check" />
            {checksFor(name, tried, !hasTailscale).map(({ opensTailscale, ...check }) => (
              <ListRow key={check.title} {...check} lines={2} onPress={opensTailscale ? openTailscale : undefined} />
            ))}
          </View>
        )}
      </Sheet>
    </>
  );
}

/** Counts the seconds by itself, so that the page does not render with each. */
function NextTry({ next }: { next: number | null }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return (
    <Text kind="secondLine" color="textQuiet" style={styles.next}>
      {nextTry(next, now)}
    </Text>
  );
}

const styles = StyleSheet.create({
  sheet: { flexGrow: 1, marginTop: space.stage },
  action: { paddingHorizontal: space.margin, gap: space.inner },
  next: { textAlign: 'center' },
});
