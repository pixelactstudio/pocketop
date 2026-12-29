import { StyleSheet, View } from 'react-native';
import Animated, { FadeInUp } from 'react-native-reanimated';

import { partOf } from '@pocketop/client/format.ts';
import { INSTALLED } from '../../update.ts';
import { useClip } from '../carousel.tsx';
import { Logo } from '../logo.tsx';
import { MS } from '../motion.ts';
import { FactRow } from '../rows.tsx';
import { Text } from '../text.tsx';
import { space, useTheme } from '../theme.ts';
import { BarRow } from '../values.tsx';

const TOTAL = 42_700_000;
const PERCENT = [0, 12, 27, 41, 58, 73, 89, 100];
/** At the end the message comes, and stays for a while. */
const TIMES = [...PERCENT.map(() => 350), 2800];

export function Updates() {
  const theme = useTheme();
  const part = useClip(TIMES, PERCENT.length);
  const percent = PERCENT[part] ?? 100;
  return (
    <View>
      <Text kind="title" style={styles.title}>
        Updates
      </Text>
      <FactRow name="New version" value={INSTALLED} />
      <BarRow title="Downloading" value={`${percent}%`} share={percent / 100} note={partOf((TOTAL * percent) / 100, TOTAL)} />
      {part === PERCENT.length ? (
        <Animated.View entering={FadeInUp.duration(MS.turn)} style={[styles.message, { backgroundColor: theme.sheet }]}>
          <Logo size="word" height={28} />
          <View style={styles.words}>
            <Text kind="textStrong">{`Pocketop ${INSTALLED} is ready`}</Text>
            <Text color="textQuiet">Tap to install it.</Text>
          </View>
        </Animated.View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  title: { padding: space.margin },
  message: { flexDirection: 'row', alignItems: 'center', gap: 14, margin: 12, padding: 16, borderRadius: 24 },
  words: { flex: 1, gap: 2 },
});
