// What the machines told, and a state said in a word.
import { useState, type ReactNode } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import Animated, { useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated';
import { scheduleOnRN } from 'react-native-worklets';

import { Button } from './button.tsx';
import { Arrow, Icon, type IconName } from './icon.tsx';
import { Circle } from './mark.tsx';
import { EASE, MS, useReducedMotion } from './motion.ts';
import { SIGNS, type Severity } from './rows.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

/** An alert of one of the machines. The row opens it, the dots open what can be done with it. */
export function NotificationRow({
  severity = 'info',
  ended = false,
  isNew = false,
  title,
  machine,
  what,
  time,
  onPress,
  onMore,
}: {
  severity?: Severity;
  ended?: boolean;
  /** Not seen yet. */
  isNew?: boolean;
  title: string;
  machine: string;
  /** Such as `Service failed`, or how long it took. */
  what: string;
  time: string;
  onPress: () => void;
  onMore: () => void;
}) {
  const theme = useTheme();
  const sign = ended ? ({ icon: 'done', color: 'textFaint' } as const) : SIGNS[severity];
  return (
    <View style={styles.notification}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={[isNew && 'new', ended ? 'ended' : severity !== 'info' && severity, title, machine, what, time]
          .filter(Boolean)
          .join(', ')}
        onPress={onPress}
        style={({ pressed }) => [styles.row, pressed && { backgroundColor: theme.pressed }]}
      >
        <Circle icon={sign.icon} color={sign.color} />
        <View style={styles.words}>
          <Text kind="rowName" color={ended ? 'textQuiet' : 'text'} numberOfLines={1} ellipsizeMode="middle">
            {title}
          </Text>
          <View style={styles.where}>
            <Text kind="secondLineMedium" color={ended ? 'textQuiet' : 'text'} numberOfLines={1} style={styles.machine}>
              {machine}
            </Text>
            <Text kind="secondLine" color="textQuiet" numberOfLines={1} style={styles.grow}>
              {what}
            </Text>
          </View>
        </View>
        <View style={styles.time}>
          <Text kind="secondLine" color="textQuiet">
            {time}
          </Text>
        </View>
      </Pressable>
      {isNew ? <View style={[styles.new, { backgroundColor: theme.accent }]} /> : null}
      <Pressable accessibilityRole="button" accessibilityLabel={`More for ${title}`} onPress={onMore} style={styles.more}>
        <Icon name="more" color="chevron" />
      </Pressable>
    </View>
  );
}

/** An alert that is ignored: where, and for how long. */
export function IgnoredRow({
  title,
  machine,
  until,
  onBringBack,
}: {
  title: string;
  machine: string;
  /** Such as "until it changes". */
  until: string;
  onBringBack: () => void;
}) {
  return (
    <View style={styles.ignored}>
      <View accessible accessibilityLabel={`${title}, ${machine}, ignored ${until}`} style={styles.ignoredWords}>
        <Circle icon="muted" color="textQuiet" />
        <View style={styles.words}>
          <Text kind="rowName" numberOfLines={2}>
            {title}
          </Text>
          {/* The button takes much room, so the time goes to a line of its own when it has to. */}
          <View style={[styles.where, styles.wraps]}>
            <Text kind="secondLineMedium" numberOfLines={1} style={styles.shrink}>
              {machine}
            </Text>
            <Text kind="secondLine" color="textQuiet">
              {until}
            </Text>
          </View>
        </View>
      </View>
      <Button kind="small" label="Bring back" onPress={onBringBack} />
    </View>
  );
}

/** What stands below a notification while a finger moves it. */
export function SwipeBack({ does }: { does: 'ignore' | 'keep' }) {
  const theme = useTheme();
  return (
    <View style={[styles.swipe, { backgroundColor: theme.track, justifyContent: does === 'ignore' ? 'flex-end' : 'flex-start' }]}>
      <Icon name={does === 'ignore' ? 'muted' : 'keep'} />
      <Text kind="textMedium">{does === 'ignore' ? 'Ignore' : 'Keep in front'}</Text>
    </View>
  );
}

/**
 * A swipe does the same as the dots, faster: to the left ignores, to the right keeps in front.
 * TalkBack users have the dots. Without `onKeep` it only goes to the left.
 */
export function Swipe({ children, onIgnore, onKeep }: { children: ReactNode; onIgnore: () => void; onKeep?: () => void }) {
  const theme = useTheme();
  const still = useReducedMotion();
  const [width, setWidth] = useState(0);
  const move = useSharedValue(0);
  const most = onKeep ? Infinity : 0;
  const drag = Gesture.Pan()
    .activeOffsetX([-16, 16])
    .failOffsetY([-12, 12])
    .onUpdate(({ translationX }) => {
      move.set(Math.min(most, translationX));
    })
    .onEnd(({ translationX }) => {
      if (translationX < -width / 3) scheduleOnRN(onIgnore);
      else if (onKeep && translationX > width / 3) scheduleOnRN(onKeep);
      move.set(withTiming(0, { duration: still ? 0 : MS.change, easing: EASE }));
    });
  const front = useAnimatedStyle(() => ({ transform: [{ translateX: move.get() }] }));
  const ignore = useAnimatedStyle(() => ({ opacity: move.get() < 0 ? 1 : 0 }));
  const keep = useAnimatedStyle(() => ({ opacity: move.get() > 0 ? 1 : 0 }));
  return (
    <View onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
      <Animated.View style={[StyleSheet.absoluteFill, ignore]}>
        <SwipeBack does="ignore" />
      </Animated.View>
      <Animated.View style={[StyleSheet.absoluteFill, keep]}>
        <SwipeBack does="keep" />
      </Animated.View>
      <GestureDetector gesture={drag}>
        <Animated.View style={[{ backgroundColor: theme.sheet }, front]}>{children}</Animated.View>
      </GestureDetector>
    </View>
  );
}

type StateName = 'fine' | 'ended' | 'asleep' | 'off' | 'failed' | 'warning' | 'info';

const STATES: Record<StateName, { icon: IconName; color: 'text' | 'textQuiet' | 'critical' | 'warning' }> = {
  fine: { icon: 'fine', color: 'text' },
  ended: { icon: 'fine', color: 'textQuiet' },
  asleep: { icon: 'asleep', color: 'textQuiet' },
  off: { icon: 'off', color: 'textQuiet' },
  failed: { icon: 'critical', color: 'critical' },
  warning: { icon: 'warning', color: 'warning' },
  info: { icon: 'info', color: 'text' },
};

/** A state on the stage: a word of 24 with its sign, never in the size of a number. */
export function StateWord({
  state,
  word,
  beside,
  second,
  children,
  onPress,
}: {
  state: keyof typeof STATES;
  word: string;
  /** Since when, beside the word: "since 06:52". */
  beside?: string;
  /** Below it: since when, or what it is about. */
  second?: string;
  /** Figures that belong to it, at the right. */
  children?: ReactNode;
  /** Opens the alert. */
  onPress?: () => void;
}) {
  const { icon, color } = STATES[state];
  const left = (
    <>
      <View style={styles.stateLine}>
        <Icon name={icon} size={24} color={color} />
        <Text kind="title" color={color} numberOfLines={1} style={styles.shrink}>
          {word}
        </Text>
        {beside ? (
          <Text kind="paragraph" color="textQuiet" numberOfLines={1}>
            {beside}
          </Text>
        ) : null}
        {onPress ? <Arrow /> : null}
      </View>
      {second ? <Text color="textQuiet">{second}</Text> : null}
    </>
  );
  return (
    <View style={styles.state}>
      {onPress ? (
        <Pressable accessibilityRole="button" accessibilityLabel={[word, beside, second].filter(Boolean).join(', ')} onPress={onPress} style={styles.stateLeft}>
          {left}
        </Pressable>
      ) : (
        <View accessible accessibilityLabel={[word, beside, second].filter(Boolean).join(', ')} style={styles.stateLeft}>
          {left}
        </View>
      )}
      {children ? <View style={styles.figures}>{children}</View> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  grow: { flex: 1 },
  shrink: { flexShrink: 1 },
  notification: { flexDirection: 'row' },
  // The time stands left of the dots, which lie over the row so that each can be pressed.
  row: { flex: 1, minHeight: 74, flexDirection: 'row', gap: space.mark, paddingTop: 13, paddingBottom: 13, paddingLeft: space.margin, paddingRight: 48 },
  words: { flex: 1, gap: 1 },
  where: { flexDirection: 'row', gap: 6 },
  wraps: { flexWrap: 'wrap' },
  // A long name leaves room for the rule or the time beside it.
  machine: { flexShrink: 1, maxWidth: '60%' },
  time: { height: 22, justifyContent: 'center' },
  more: { position: 'absolute', right: 2, top: 13, width: 48, height: 48, alignItems: 'center', paddingTop: 1 },
  new: { position: 'absolute', left: 4, top: 29, width: 8, height: 8, borderRadius: 4 },
  ignored: { flexDirection: 'row', alignItems: 'center', gap: space.mark, paddingHorizontal: space.margin, paddingVertical: 12 },
  ignoredWords: { flex: 1, flexDirection: 'row', alignItems: 'center', gap: space.mark },
  swipe: { flex: 1, minHeight: 72, flexDirection: 'row', alignItems: 'center', gap: 10, paddingHorizontal: 24 },
  state: { flexDirection: 'row', gap: space.mark, paddingTop: 10, paddingBottom: 12, paddingHorizontal: space.margin },
  stateLeft: { flex: 1, gap: 2 },
  stateLine: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  figures: { flexDirection: 'row', gap: space.margin, alignItems: 'flex-start' },
});
