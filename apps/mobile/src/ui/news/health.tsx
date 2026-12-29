import { StyleSheet, View } from 'react-native';
import Animated, { FadeIn } from 'react-native-reanimated';

import { AlertLine } from '../alerts.tsx';
import { useClip } from '../carousel.tsx';
import { DiskHealthFacts } from '../disk-health.tsx';
import { MS } from '../motion.ts';
import { Text } from '../text.tsx';
import { space } from '../theme.ts';

const DRIVE = { drives: ['sda'], wearPercent: 71, hours: 31_204 };

/** The drive is well, then it says that it is failing. */
const TIMES = [1800, 3400];

export function Health() {
  const failing = useClip(TIMES, 1) === 1;
  return (
    <View>
      <Text kind="title" style={styles.title}>
        /backup
      </Text>
      <Animated.View key={String(failing)} entering={FadeIn.duration(MS.change)}>
        {failing ? <AlertLine severity="critical" text="Disk /backup: failing" since="since 08:14" /> : null}
        <DiskHealthFacts health={{ ...DRIVE, failing, badSectors: failing ? 112 : 0 }} level={7} />
      </Animated.View>
    </View>
  );
}

const styles = StyleSheet.create({ title: { padding: space.margin } });
