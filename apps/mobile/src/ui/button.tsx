import { use, type PropsWithChildren, type ReactNode } from 'react';
import { Pressable, ScrollView, StyleSheet, View } from 'react-native';
import Animated from 'react-native-reanimated';

import { Icon, Spinner, type IconName } from './icon.tsx';
import { MS, useReducedMotion } from './motion.ts';
import { PaneWidth } from './panes.ts';
import { Text } from './text.tsx';
import { useTheme, type Color } from './theme.ts';

const KINDS = {
  /** The one thing to do on a page. */
  main: ['chosen', 'onChosen'],
  /** The other choice beside it. */
  quiet: ['raised', 'text'],
  /** Takes something away and asks first. */
  dangerQuiet: ['criticalTint', 'critical'],
  /** Does it, only in the sheet that asks. */
  danger: ['badgeCritical', 'onBadgeCritical'],
  /** Inside a row. */
  small: ['raised', 'text'],
} satisfies Record<string, [Color, Color]>;

/** A download says every half second how far it is. */
const FILL_MS = 500;

export function Button({
  label,
  kind = 'main',
  icon,
  working = false,
  share,
  off = false,
  onPress,
}: {
  /** While `working`, what is happening now, such as "Ending ffmpeg". */
  label: string;
  kind?: keyof typeof KINDS;
  icon?: IconName;
  working?: boolean;
  /** How far the work is, from 0 to 1. Fills the button, which cannot be tapped meanwhile. */
  share?: number;
  off?: boolean;
  onPress: () => void;
}) {
  const theme = useTheme();
  const still = useReducedMotion();
  const filling = share !== undefined;
  // The words lie over both the full and the empty part, so they need a ground that suits them in both.
  const [fill, words] = KINDS[filling ? 'quiet' : kind] as [Color, Color];
  const small = kind === 'small';
  return (
    <Pressable
      accessibilityRole={filling ? 'progressbar' : 'button'}
      accessibilityLabel={label}
      accessibilityState={{ busy: working || filling, disabled: working || filling || off }}
      accessibilityValue={filling ? { min: 0, max: 100, now: Math.round(share * 100) } : undefined}
      disabled={working || filling || off}
      onPress={onPress}
      hitSlop={small ? 4 : 0}
      style={({ pressed }) => [
        styles.button,
        small && styles.small,
        { backgroundColor: theme[fill], opacity: off ? 0.4 : working ? 0.82 : pressed ? 0.85 : 1 },
      ]}
    >
      {filling ? (
        <Animated.View
          style={[
            styles.filled,
            {
              width: `${share * 100}%`,
              backgroundColor: theme.fadeFrom,
              transitionProperty: 'width',
              transitionDuration: still ? 0 : FILL_MS,
              transitionTimingFunction: 'linear',
            },
          ]}
        />
      ) : null}
      {working ? (
        <Spinner size={small ? 16 : 20} color={words} />
      ) : icon ? (
        <Icon name={icon} size={small ? 16 : 20} color={words} />
      ) : null}
      <Text kind={small ? 'textMedium' : 'button'} color={words} style={styles.label}>
        {label}
      </Text>
    </Pressable>
  );
}

/** An action of the top bar or of a graph. 48 to touch, 40 to see. */
export function IconButton({
  icon,
  label,
  isNew = false,
  chosen = false,
  off = false,
  onPress,
}: {
  icon: IconName;
  label: string;
  /** What it does is on. */
  chosen?: boolean;
  /** Something is there that the user has not seen. */
  isNew?: boolean;
  off?: boolean;
  onPress: () => void;
}) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={isNew ? `${label}, something new` : label}
      accessibilityState={{ disabled: off, selected: chosen }}
      disabled={off}
      onPress={onPress}
      style={[styles.hit, off && styles.off]}
    >
      {({ pressed }) => (
        <View style={[styles.circle, { backgroundColor: chosen ? theme.chosen : pressed ? theme.raised : theme.sheet }]}>
          <Icon name={icon} color={chosen ? 'onChosen' : 'text'} />
          {isNew ? (
            <View style={[styles.newRing, { backgroundColor: theme.sheet }]}>
              <View style={[styles.newDot, { backgroundColor: theme.accent }]} />
            </View>
          ) : null}
        </View>
      )}
    </Pressable>
  );
}

/** A sign before the words of a chip, and what it means for TalkBack. */
export type ChipMark = { icon: IconName; label: string };

/** Changes what a page shows. The page stays. */
export function Chip({
  label,
  chosen = false,
  count,
  mark,
  more = false,
  check = false,
  onPress,
}: {
  label: string;
  chosen?: boolean;
  count?: number;
  mark?: ChipMark;
  /** Opens a sheet with more to choose from. */
  more?: boolean;
  /** Several of the row can be chosen. */
  check?: boolean;
  onPress: () => void;
}) {
  const theme = useTheme();
  const words = chosen ? 'onChosen' : 'textQuiet';
  // A page of an unfolded phone is narrower than a phone, and the five of the overview stay in sight.
  const pane = use(PaneWidth);
  return (
    <Pressable
      accessibilityRole={more ? 'button' : check ? 'checkbox' : 'radio'}
      accessibilityState={more ? {} : { checked: chosen }}
      accessibilityLabel={[label, count, mark?.label].filter((part) => part !== undefined).join(', ')}
      onPress={onPress}
      hitSlop={{ top: 4, bottom: 4 }}
    >
      {({ pressed }) => (
        <Animated.View
          style={[
            styles.chip,
            pane !== null && pane < 400 && styles.nearer,
            {
              backgroundColor: chosen ? theme.chosen : pressed ? theme.raised : 'transparent',
              opacity: chosen && pressed ? 0.85 : 1,
              transitionProperty: 'backgroundColor',
              transitionDuration: MS.change,
            },
          ]}
        >
          {mark ? <Icon name={mark.icon} size={16} color={words} /> : null}
          <Text kind="textMedium" color={words}>
            {label}
          </Text>
          {count === undefined ? null : (
            <Text color={chosen ? 'onChosen' : 'textFaint'}>{count}</Text>
          )}
          {more ? <Icon name="unfold" size={16} color={words} /> : null}
        </Animated.View>
      )}
    </Pressable>
  );
}

/** A row of chips that scrolls sideways when they do not fit. */
export function Chips<T extends string>({
  label,
  options,
  names,
  counts,
  marks,
  value,
  onChange,
  top = 16,
  bottom = 20,
  after,
  end,
}: PropsWithChildren<{
  /** What is chosen here, for TalkBack. */
  label: string;
  options: readonly T[];
  /** What stands on them, where the options themselves are not words. */
  names?: Record<T, string>;
  counts?: Partial<Record<T, number>>;
  marks?: Partial<Record<T, ChipMark>>;
  value: T;
  onChange: (value: T) => void;
  /** 16 and 20 below a graph, 8 and 14 above the lines of a log, 10 and 20 above events. */
  top?: number;
  bottom?: number;
  /** Such as a chip that opens a sheet, right after the others. */
  after?: ReactNode;
  /** Such as the chip that says by what is counted. It stands at the right when there is room. */
  end?: ReactNode;
}>) {
  const pane = use(PaneWidth);
  const narrow = pane !== null && pane < 400;
  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      accessibilityRole="radiogroup"
      accessibilityLabel={label}
      contentContainerStyle={[styles.chips, narrow && styles.close, { paddingTop: top, paddingBottom: bottom }]}
      // A row of chips is as high as its chips, not as high as the room it gets.
      style={styles.stay}
    >
      {options.map((option) => (
        <Chip
          key={option}
          label={names?.[option] ?? option}
          count={counts?.[option]}
          mark={marks?.[option]}
          chosen={option === value}
          onPress={() => onChange(option)}
        />
      ))}
      {after}
      {end ? <View style={styles.end}>{end}</View> : null}
    </ScrollView>
  );
}

/** One of a few pages or spans of time. */
export function Segments<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: readonly T[];
  value: T;
  onChange: (value: T) => void;
}) {
  const theme = useTheme();
  return (
    <View
      accessibilityRole="radiogroup"
      accessibilityLabel={label}
      style={[styles.segments, { backgroundColor: theme.raised }]}
    >
      {options.map((option) => {
        const chosen = option === value;
        return (
          <Pressable
            key={option}
            accessibilityRole="radio"
            accessibilityState={{ checked: chosen }}
            onPress={() => onChange(option)}
            hitSlop={{ top: 6, bottom: 6 }}
            style={styles.grow}
          >
            <Animated.View
              style={[
                styles.segment,
                {
                  backgroundColor: chosen ? theme.segment : 'transparent',
                  transitionProperty: 'backgroundColor',
                  transitionDuration: MS.change,
                },
              ]}
            >
              <Text
                kind="textMedium"
                color={chosen ? 'text' : 'textQuiet'}
                numberOfLines={1}
                // A long word in a narrow row gets smaller instead of losing its end.
                adjustsFontSizeToFit
                maxFontSizeMultiplier={1.4}
              >
                {option}
              </Text>
            </Animated.View>
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  button: {
    minHeight: 52,
    borderRadius: 26,
    paddingHorizontal: 20,
    paddingVertical: 6,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 8,
    overflow: 'hidden',
  },
  filled: { position: 'absolute', left: 0, top: 0, bottom: 0 },
  small: { minHeight: 40 },
  label: { flexShrink: 1, textAlign: 'center' },
  hit: { width: 48, height: 48, alignItems: 'center', justifyContent: 'center' },
  off: { opacity: 0.4 },
  circle: { width: 40, height: 40, borderRadius: 20, alignItems: 'center', justifyContent: 'center' },
  newRing: { position: 'absolute', left: 17, top: 3, width: 13, height: 13, borderRadius: 7, alignItems: 'center', justifyContent: 'center' },
  newDot: { width: 8, height: 8, borderRadius: 4 },
  chip: {
    minHeight: 40,
    borderRadius: 20,
    paddingHorizontal: 10,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 5,
  },
  nearer: { paddingHorizontal: 6 },
  chips: { paddingHorizontal: 16, gap: 3, flexGrow: 1 },
  close: { gap: 1 },
  stay: { flexGrow: 0, flexShrink: 0 },
  end: { flexGrow: 1, flexDirection: 'row', justifyContent: 'flex-end' },
  segments: { flexDirection: 'row', borderRadius: 22, padding: 4 },
  segment: { minHeight: 36, borderRadius: 18, alignItems: 'center', justifyContent: 'center', paddingHorizontal: 4 },
  grow: { flex: 1 },
});
