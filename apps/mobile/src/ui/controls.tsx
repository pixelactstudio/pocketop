import { Pressable, StyleSheet, View } from 'react-native';
import Animated from 'react-native-reanimated';

import { Icon } from './icon.tsx';
import { MS, useReducedMotion } from './motion.ts';
import { useTheme } from './theme.ts';

/**
 * Turns something on or off at once, without Save. Inside a row that can be pressed, leave out
 * `onChange`: then it only shows the state, and the row says it to TalkBack.
 */
export function Switch({
  on,
  label,
  disabled = false,
  onChange,
}: {
  on: boolean;
  label?: string;
  disabled?: boolean;
  onChange?: (on: boolean) => void;
}) {
  const theme = useTheme();
  const still = useReducedMotion();
  const pill = (
    <Animated.View
      style={[
        styles.pill,
        {
          backgroundColor: on ? theme.chosen : theme.track,
          transitionProperty: 'backgroundColor',
          transitionDuration: MS.change,
        },
      ]}
    >
      <Animated.View
        style={[
          styles.knob,
          {
            backgroundColor: on ? theme.onChosen : theme.textQuiet,
            transform: [{ translateX: on ? 18 : 0 }],
            transitionProperty: ['transform', 'backgroundColor'],
            transitionDuration: still ? 0 : MS.change,
          },
        ]}
      />
    </Animated.View>
  );
  if (!onChange) return pill;
  return (
    <Pressable
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityState={{ checked: on, disabled }}
      disabled={disabled}
      onPress={() => onChange(!on)}
      // The whole height of its row can be touched.
      hitSlop={{ top: 19, bottom: 19, left: 8, right: 8 }}
    >
      {pill}
    </Pressable>
  );
}

/** The square of a row where several can be chosen. */
export function CheckBox({ checked }: { checked: boolean }) {
  const theme = useTheme();
  return (
    <View style={[styles.box, checked ? { backgroundColor: theme.chosen } : { borderWidth: 1.5, borderColor: theme.textFaint }]}>
      {checked ? <Icon name="done" size={16} color="onChosen" /> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  pill: { width: 44, height: 26, borderRadius: 13, paddingHorizontal: 3, justifyContent: 'center' },
  knob: { width: 20, height: 20, borderRadius: 10 },
  box: { width: 24, height: 24, borderRadius: 8, alignItems: 'center', justifyContent: 'center' },
});
