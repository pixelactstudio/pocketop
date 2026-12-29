// Pictures of the app, side by side, above a sheet whose words change with them: the first run, and
// what is new. A picture is made of the parts of the app, with values of its own.
import { createContext, use, useEffect, useRef, useState, type ReactNode } from 'react';
import { StyleSheet, useWindowDimensions, View } from 'react-native';
import Animated, { useAnimatedReaction, useAnimatedScrollHandler, useSharedValue } from 'react-native-reanimated';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { scheduleOnRN } from 'react-native-worklets';

import { Button, IconButton } from './button.tsx';
import { PageDots } from './first-run.tsx';
import { useKept } from './kept.ts';
import { useReducedMotion } from './motion.ts';
import { Sheet } from './sheet.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

export type Slide = {
  title: string;
  text: string;
  picture: ReactNode;
  /** What the picture shows, for TalkBack. */
  label: string;
};

const Plays = createContext(false);

/**
 * Which part of a clip is on, for a picture that moves. Each takes its time in milliseconds, then it
 * begins again. It stands still at `rest` with reduced motion, and while another slide is shown.
 */
export function useClip(times: readonly number[], rest: number): number {
  const still = useReducedMotion();
  const plays = use(Plays) && !still;
  const [part, setPart] = useState(0);
  useEffect(() => {
    if (!plays) return;
    const timer = setTimeout(() => setPart((part + 1) % times.length), times[part]);
    return () => clearTimeout(timer);
  }, [plays, part, times]);
  return plays ? part : rest;
}

export function Carousel({
  slides,
  first = 0,
  action,
  next,
  onClose,
}: {
  slides: readonly Slide[];
  /** The slide to begin with. */
  first?: number;
  /** On the last slide, and on all of them without `next`. */
  action: { label: string; onPress: () => void };
  /** The button leads to the next slide first, with this word on it. */
  next?: string;
  onClose?: () => void;
}) {
  const theme = useTheme();
  const still = useReducedMotion();
  const { top, bottom } = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const pictures = useRef<Animated.ScrollView>(null);
  // Kept, so that another density shows the same slide.
  const [at, setAt] = useKept('slide', () => first);
  // Only once: a later one would jump back to it when the width changes.
  const [opened] = useState(() => ({ x: at * width, y: 0 }));
  const last = slides.length - 1;
  /** Between two slides while a finger moves. */
  const page = useSharedValue(at);
  const scroll = useAnimatedScrollHandler((event) => {
    page.set(event.contentOffset.x / event.layoutMeasurement.width);
  });
  useAnimatedReaction(
    () => Math.round(page.value),
    (now, before) => {
      if (now !== before) scheduleOnRN(setAt, Math.min(last, Math.max(0, now)));
    },
  );
  const { title, text } = slides[at]!;

  return (
    <View style={[styles.fill, { backgroundColor: theme.stage, paddingTop: top }]}>
      <Animated.ScrollView
        ref={pictures}
        horizontal
        pagingEnabled
        showsHorizontalScrollIndicator={false}
        contentOffset={opened}
        // Another width moves the slides: the one that is on stands straight again.
        onContentSizeChange={() => pictures.current?.scrollTo({ x: at * width, animated: false })}
        onScroll={scroll}
        scrollEventThrottle={16}
        style={styles.fill}
      >
        {slides.map(({ picture, label }, index) => (
          <View key={label} accessible accessibilityLabel={label} style={{ width }}>
            {/* Cut off at the sheet. Only to look at. */}
            <View pointerEvents="none" importantForAccessibility="no-hide-descendants" style={styles.picture}>
              <Plays value={index === at}>{picture}</Plays>
            </View>
          </View>
        ))}
      </Animated.ScrollView>
      {onClose ? (
        <View style={[styles.close, { top: top + 8 }]}>
          <IconButton icon="close" label="Close" onPress={onClose} />
        </View>
      ) : null}
      <Sheet style={[styles.sheet, { paddingBottom: bottom + 12 }]}>
        <View style={styles.words} accessibilityLiveRegion="polite">
          <Text kind="welcome" accessibilityRole="header" style={styles.title}>
            {title}
          </Text>
          <Text kind="paragraph" color="textQuiet" style={styles.say}>
            {text}
          </Text>
          {slides.length > 1 ? <PageDots pages={slides.length} page={page} /> : null}
          <View style={styles.action}>
            {next && at < last ? (
              <Button label={next} onPress={() => pictures.current?.scrollTo({ x: (at + 1) * width, animated: !still })} />
            ) : (
              <Button {...action} />
            )}
          </View>
        </View>
      </Sheet>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  picture: { flex: 1, overflow: 'hidden', width: '100%', maxWidth: 600, alignSelf: 'center' },
  close: { position: 'absolute', right: 8 },
  sheet: { flexGrow: 0, gap: 0, paddingTop: 24 },
  words: { paddingHorizontal: space.margin, width: '100%', maxWidth: 600, alignSelf: 'center' },
  // Two lines for each, so that the sheet keeps its height.
  title: { minHeight: 76 },
  say: { minHeight: 48, marginTop: 12, marginBottom: 16 },
  action: { marginTop: 24 },
});
