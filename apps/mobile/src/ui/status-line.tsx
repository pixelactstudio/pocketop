// A line of the first screen that says what is going on, and leads to what to do about it.
import { Pressable, StyleSheet, View } from 'react-native';

import { Arrow, Icon } from './icon.tsx';
import { Text } from './text.tsx';
import { space, useTheme, type Color } from './theme.ts';

/** As high as `LineAboveList`, whose place it can take. */
export function StatusLine({
  color,
  text,
  action,
  onPress,
  onClose,
  near = false,
}: {
  /** Of the dot. */
  color: Color;
  text: string;
  /** What the tap leads to, at the right: "Turn on". */
  action?: string;
  onPress: () => void;
  /** With it, the line can be hidden. */
  onClose?: (() => void) | null;
  /** Another line follows, and both stand close together. */
  near?: boolean;
}) {
  const theme = useTheme();
  return (
    <View style={styles.line}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={action ? `${text}. ${action}` : text}
        onPress={onPress}
        style={({ pressed }) => [styles.words, near && styles.near, pressed && styles.pressed]}
      >
        <View style={[styles.dot, { backgroundColor: theme[color] }]} />
        <Text kind="textMedium" numberOfLines={1} style={styles.text}>
          {text}
        </Text>
        {action ? <Text kind="textMedium">{action}</Text> : null}
        <Arrow size={16} color="textQuiet" />
      </Pressable>
      {onClose ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`Hide “${text}”`}
          onPress={onClose}
          hitSlop={{ right: space.margin }}
          style={({ pressed }) => [styles.close, near && styles.near, pressed && styles.pressed]}
        >
          <Icon name="close" size={16} color="textQuiet" />
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  // The space below belongs to what can be tapped, so that a finger finds it.
  line: { flexDirection: 'row', paddingHorizontal: space.margin },
  words: { flex: 1, minHeight: 44, paddingBottom: 12, flexDirection: 'row', alignItems: 'center', gap: 4 },
  dot: { width: 8, height: 8, borderRadius: 4, marginRight: 4 },
  text: { flex: 1 },
  close: { width: 32, minHeight: 44, paddingBottom: 12, alignItems: 'flex-end', justifyContent: 'center' },
  near: { minHeight: 30, paddingBottom: 0 },
  pressed: { opacity: 0.6 },
});
