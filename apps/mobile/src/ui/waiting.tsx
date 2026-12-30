// A page of a machine before its first values arrived: rows that hold their places while it reads,
// or why it cannot be reached.
import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import type { State } from '@pocketop/client/connection.ts';

import { Button } from './button.tsx';
import { useEntry } from './machine.tsx';
import { WaitingRow } from './rows.tsx';
import { Sheet } from './sheet.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';

export function Waiting({ state }: { state: State }) {
  const router = useRouter();
  const { machine, connection } = useEntry();
  const { status, problem } = state;
  if (status !== 'offline' && status !== 'refused') {
    return (
      <Sheet style={styles.sheet}>
        <View>
          {[0, 1, 2, 3, 4].map((row) => (
            <WaitingRow key={row} />
          ))}
        </View>
      </Sheet>
    );
  }
  // In few words, as some of these pages do not scroll. All of it stands on a page of its own.
  return (
    <Sheet style={styles.sheet}>
      <View style={styles.why}>
        <Text kind="section" accessibilityRole="header">
          {status === 'refused' ? 'The machine refused this phone' : 'Offline'}
        </Text>
        {problem ? (
          <Text kind="paragraph" color="textQuiet" accessibilityLiveRegion="polite">
            {problem}
          </Text>
        ) : null}
        {status === 'refused' ? (
          <>
            <Button label="Pair again" onPress={() => router.push('/add')} />
            <Button label="Try again" kind="quiet" onPress={() => connection.start()} />
          </>
        ) : (
          <>
            <Button label="Try now" onPress={() => connection.start()} />
            <Button
              label="What to check"
              kind="quiet"
              onPress={() => router.push({ pathname: '/machine/[id]/offline', params: { id: machine.fingerprint } })}
            />
          </>
        )}
      </View>
    </Sheet>
  );
}

/** A sentence in place of a list or a graph, such as why it is empty. With `onRetry` it asks again. */
export function Says({ text, onRetry }: { text: string; onRetry?: () => void }) {
  return (
    <View style={styles.says}>
      <Text kind="paragraph" color="textQuiet" accessibilityLiveRegion="polite">
        {text}
      </Text>
      {onRetry ? (
        <View style={styles.retry}>
          <Button kind="small" label="Try again" onPress={onRetry} />
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  says: { paddingHorizontal: space.margin, gap: space.mark },
  retry: { flexDirection: 'row', paddingBottom: space.inner },
  why: { paddingHorizontal: space.margin, gap: space.inner },
  sheet: { flexGrow: 1, marginTop: space.inner },
});
