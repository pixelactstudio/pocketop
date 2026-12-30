import { StyleSheet, View } from 'react-native';
import Animated, { FadeIn } from 'react-native-reanimated';

import { Button } from '../button.tsx';
import { useClip } from '../carousel.tsx';
import { MS } from '../motion.ts';
import { MachineToAdd } from '../several.tsx';
import { Text } from '../text.tsx';
import { space } from '../theme.ts';

const MACHINES = [
  ['atlas', '192.168.1.20'],
  ['nova', '192.168.1.21'],
  ['pico', '192.168.1.22'],
] as const;

/** What the link holds, and then one machine after the other is added. */
const TIMES = [1600, 700, 700, 700, 1600];

export function Share() {
  const part = useClip(TIMES, 0);
  return (
    <View>
      <Text kind="title" style={styles.title}>
        Add 3 machines?
      </Text>
      {MACHINES.map(([name, host], index) => {
        const added = part > index + 1;
        const adding = part === index + 1;
        return (
          <Animated.View key={`${name} ${added} ${adding}`} entering={part > 0 ? FadeIn.duration(MS.change) : undefined}>
            <MachineToAdd name={name} second={host} adding={adding} added={added ? 'added' : undefined} />
          </Animated.View>
        );
      })}
      {part < TIMES.length - 1 ? (
        <View style={styles.button}>
          <Button label={part === 0 ? 'Add all 3' : 'Adding'} working={part > 0} onPress={() => {}} />
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  title: { padding: space.margin },
  button: { paddingHorizontal: space.margin, paddingTop: 16 },
});
