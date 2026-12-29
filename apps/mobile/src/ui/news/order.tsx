import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import Animated from 'react-native-reanimated';

import { useClip } from '../carousel.tsx';
import { Spark } from '../graphs/spark.tsx';
import { MachineRowSmall } from '../machine-row.tsx';
import { MS } from '../motion.ts';
import { Text } from '../text.tsx';
import { space, useTheme } from '../theme.ts';

const DAY = 24 * 3_600_000;
const MACHINES = [
  ['atlas', 34, 'Ubuntu', 'Memory 61%, disk 91%'],
  ['nova', 12, 'Fedora', 'Memory 44%, disk 58%'],
  ['pico', 7, 'Raspberry Pi OS', 'Memory 29%, disk 38%'],
  ['depot', 6, 'Debian', 'Memory 35%, disk 72%'],
  ['forge', 3, 'Debian', 'Memory 52%, disk 47%'],
] as const;

/** The list, nova is held, it is above atlas, and the finger is gone. */
const TIMES = [900, 600, 1300, 1400];

export function Order() {
  const theme = useTheme();
  const part = useClip(TIMES, 2);
  const [height, setHeight] = useState(0);
  const held = part === 1 || part === 2;
  const moved = part >= 2;
  return (
    <View>
      <Text kind="title" style={styles.title}>
        Machines
      </Text>
      {MACHINES.map(([name, cpu, system, summary], index) => {
        const isNova = index === 1;
        return (
          <Animated.View
            key={name}
            onLayout={isNova ? ({ nativeEvent }) => setHeight(nativeEvent.layout.height) : undefined}
            style={[
              isNova && styles.above,
              isNova && held && [styles.held, { backgroundColor: theme.raised }],
              { transform: [{ translateY: !moved ? 0 : isNova ? -height : index === 0 ? height : 0 }] },
              // Not when the clip begins again.
              part > 0 && { transitionProperty: 'transform', transitionDuration: MS.turn, transitionTimingFunction: 'ease-out' },
            ]}
          >
            <MachineRowSmall
              name={name}
              cpu={cpu}
              system={system}
              summary={summary}
              graph={
                <Spark
                  points={Array.from({ length: 49 }, (_, step) => ({
                    time: step * (DAY / 48),
                    value: cpu + 10 + 9 * Math.sin((step + index * 9) / (2 + index)),
                  }))}
                  range={{ from: 0, to: DAY }}
                  width={72}
                  height={36}
                />
              }
            />
            {isNova && held ? <View style={[styles.finger, { backgroundColor: theme.mark }]} /> : null}
          </Animated.View>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  title: { padding: space.margin },
  above: { zIndex: 1 },
  held: { borderRadius: 18 },
  finger: { position: 'absolute', right: 120, top: 8, width: 48, height: 48, borderRadius: 24, opacity: 0.5 },
});
