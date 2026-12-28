// One line of text that is never cut: where it is too long, it rests, slides to its end and back.
import { useIsFocused } from 'expo-router';
import { useEffect, useId, useRef, useState } from 'react';
import { StyleSheet, useWindowDimensions, View } from 'react-native';
import { ScrollView } from 'react-native-gesture-handler';
import Animated, { cancelAnimation, Easing, useAnimatedStyle, useSharedValue, withDelay, withSequence, withTiming } from 'react-native-reanimated';
import Svg, { Defs, LinearGradient, Rect, Stop } from 'react-native-svg';

import { useReducedMotion } from './motion.ts';
import { Text } from './text.tsx';
import { useTheme, type Color, type type } from './theme.ts';
import { isAway } from './touched.ts';

/** Before it leaves, and at its end. */
const REST_MS = 3000;
const END_MS = 1500;
/** Slow enough to read along. */
const MS_FOR_ONE = 35;
const FADE = 16;

export function Slide({
  text,
  kind,
  color,
  ground = 'stage',
  live = 'none',
}: {
  text: string;
  kind: keyof typeof type;
  color: Color;
  /** What is behind it. */
  ground?: Color;
  /** Whether TalkBack says a new text by itself. */
  live?: 'none' | 'polite';
}) {
  const still = useReducedMotion();
  const focused = useIsFocused();
  const [room, setRoom] = useState(0);
  const [wide, setWide] = useState(0);
  const large = useWindowDimensions().fontScale > 1.15;
  const move = useSharedValue(0);
  const over = room > 0 ? Math.max(0, Math.ceil(wide - room)) : 0;
  const slides = over > 0 && !still && focused;
  const latest = useRef(over);
  useEffect(() => {
    latest.current = over;
  }, [over]);
  // Not again with each new text: a value in it can change each second, and it would never leave.
  useEffect(() => {
    if (!slides) return;
    const easing = Easing.linear;
    let timer: ReturnType<typeof setTimeout>;
    const go = () => {
      const end = latest.current;
      const duration = end * MS_FOR_ONE;
      timer = setTimeout(go, REST_MS + END_MS + 2 * duration);
      if (isAway()) return;
      const back = withDelay(END_MS, withTiming(0, { duration, easing }));
      move.set(withSequence(withDelay(REST_MS, withTiming(-end, { duration, easing })), back));
    };
    go();
    return () => {
      clearTimeout(timer);
      cancelAnimation(move);
      move.set(0);
    };
  }, [slides, move]);
  const style = useAnimatedStyle(() => ({ transform: [{ translateX: move.get() }] }));
  const left = useAnimatedStyle(() => ({ opacity: Math.min(1, -move.get() / FADE) }));
  const right = useAnimatedStyle(() => ({ opacity: Math.min(1, (over + move.get()) / FADE) }));
  // Without movement it takes more lines instead.
  if (still) {
    return (
      <Text kind={kind} color={color} numberOfLines={large ? 3 : 2} style={styles.fill} accessibilityLiveRegion={live}>
        {text}
      </Text>
    );
  }
  return (
    <View style={styles.fill} pointerEvents="none" onLayout={({ nativeEvent }) => setRoom(nativeEvent.layout.width)}>
      {/* Only in something that scrolls does a text get the width that it needs. */}
      <ScrollView
        horizontal
        scrollEnabled={false}
        showsHorizontalScrollIndicator={false}
        style={styles.low}
        contentContainerStyle={styles.middle}
      >
        <Animated.View style={style} onLayout={({ nativeEvent }) => setWide(nativeEvent.layout.width)}>
          <Text kind={kind} color={color} numberOfLines={1} accessibilityLiveRegion={live}>
            {text}
          </Text>
        </Animated.View>
      </ScrollView>
      {over > 0 ? (
        <>
          <Animated.View style={[styles.fade, { left: 0 }, left]}>
            <Fade from={ground} />
          </Animated.View>
          <Animated.View style={[styles.fade, { right: 0, transform: [{ scaleX: -1 }] }, right]}>
            <Fade from={ground} />
          </Animated.View>
        </>
      ) : null}
    </View>
  );
}

/** From the ground at the left to nothing at the right. */
function Fade({ from }: { from: Color }) {
  const theme = useTheme();
  const id = useId();
  return (
    <Svg width={FADE} height="100%">
      <Defs>
        <LinearGradient id={id} x1="0" y1="0" x2="1" y2="0">
          <Stop offset="0" stopColor={theme[from]} />
          <Stop offset="1" stopColor={theme[from]} stopOpacity={0} />
        </LinearGradient>
      </Defs>
      <Rect width={FADE} height="100%" fill={`url(#${id})`} />
    </Svg>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1, justifyContent: 'center' },
  low: { flexGrow: 0 },
  middle: { alignItems: 'center' },
  fade: { position: 'absolute', top: 0, bottom: 0, width: FADE },
});
