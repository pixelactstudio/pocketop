// The answer of the list to a pull that went much further than a refresh needs.
import { useEffect, useRef } from 'react';
import { StyleSheet, useWindowDimensions, View } from 'react-native';
import { useManualGesture } from 'react-native-gesture-handler';
import Animated, { useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated';

import { stillRunning } from '../lib/all-machines.ts';
import { Icon, Spinner } from './icon.tsx';
import { EASE, useReducedMotion } from './motion.ts';
import { useNow } from './now.ts';
import { Text } from './text.tsx';

const HEIGHT = 168;
const OPENS_MS = 260;
const STAYS_MS = 5000;
/** How far down a finger goes for it. The refresh itself begins after about 130. */
const FAR = 340;

/**
 * Follows a finger over the list. The list and its refresh name `gesture` in `simultaneousWith`, or
 * the first of them to move would end it. `wasFar` says whether the last pull went far down, from the
 * top of the list.
 */
export function useFarPull() {
  // A phone on its side has less room for a finger.
  const enough = Math.min(FAR, useWindowDimensions().height / 2);
  const pull = useRef<{ offset: number; from: number | null; far: boolean }>({ offset: 0, from: null, far: false });
  const gesture = useManualGesture({
    disableReanimated: true,
    onTouchesDown: ({ allTouches: [touch] }) => {
      pull.current.from = pull.current.offset <= 0 && touch ? touch.absoluteY : null;
      pull.current.far = false;
    },
    onTouchesMove: ({ allTouches: [touch] }) => {
      const { from } = pull.current;
      if (from !== null && touch && touch.absoluteY - from > enough) pull.current.far = true;
    },
  });
  const scrolledTo = (y: number) => {
    pull.current.offset = y;
  };
  return { gesture, scrolledTo, wasFar: () => pull.current.far };
}

export function StillRunning({
  machines,
  asking,
  onGone,
}: {
  machines: Parameters<typeof stillRunning>[0];
  /** The machines are asked at this moment. */
  asking: boolean;
  onGone: () => void;
}) {
  const now = useNow();
  const still = useReducedMotion();
  const open = useSharedValue(still ? 1 : 0);
  // Large text needs more.
  const height = useSharedValue(HEIGHT);
  const gone = useRef(onGone);
  useEffect(() => {
    gone.current = onGone;
  });
  useEffect(() => {
    if (!still) open.set(withTiming(1, { duration: OPENS_MS, easing: EASE }));
  }, [still, open]);
  useEffect(() => {
    if (asking) return;
    const close = setTimeout(() => open.set(withTiming(0, { duration: still ? 0 : OPENS_MS, easing: EASE })), STAYS_MS);
    const end = setTimeout(() => gone.current(), STAYS_MS + OPENS_MS);
    return () => {
      clearTimeout(close);
      clearTimeout(end);
    };
  }, [asking, still, open]);
  const style = useAnimatedStyle(() => ({ height: height.get() * open.get() }));
  const { says, second } = asking ? { says: 'Are they still running?' } : stillRunning(machines, now);
  return (
    <Animated.View style={[styles.room, style]}>
      <View
        accessible
        accessibilityLiveRegion="polite"
        style={styles.answer}
        onLayout={({ nativeEvent }) => height.set(nativeEvent.layout.height)}
      >
        {asking ? <Spinner size={24} color="accent" /> : <Icon name={second ? 'offline' : 'fine'} size={24} color={second ? 'textQuiet' : 'accent'} />}
        <View style={styles.words}>
          <Text kind="paragraph" style={styles.middle}>
            {says}
          </Text>
          {second ? (
            <Text kind="secondLine" color="textQuiet" style={styles.middle}>
              {second}
            </Text>
          ) : null}
        </View>
      </View>
    </Animated.View>
  );
}

const styles = StyleSheet.create({
  room: { overflow: 'hidden', justifyContent: 'flex-end' },
  answer: { minHeight: HEIGHT, alignItems: 'center', justifyContent: 'center', gap: 12, paddingHorizontal: 24, paddingVertical: 16 },
  words: { gap: 2 },
  middle: { textAlign: 'center' },
});
