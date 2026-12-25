// The parts of the first run: page dots, the command to type, the short code and the camera frame.
import { useEffect, useEffectEvent } from 'react';
import { Pressable, StyleSheet, TextInput, View } from 'react-native';
import Animated, {
  interpolate,
  useAnimatedProps,
  useAnimatedStyle,
  useDerivedValue,
  useSharedValue,
  withTiming,
  type SharedValue,
} from 'react-native-reanimated';
import Svg, { Circle, Path, Rect } from 'react-native-svg';

import { Icon } from './icon.tsx';
import { EASE, MS, useReducedMotion } from './motion.ts';
import { Text } from './text.tsx';
import { radius, space, useTheme } from './theme.ts';

function Dot({ at, page }: { at: number; page: SharedValue<number> }) {
  const theme = useTheme();
  const style = useAnimatedStyle(() => {
    // The long dot moves with the finger: both neighbours share its length.
    const near = Math.max(0, 1 - Math.abs(page.get() - at));
    return { width: 8 + near * 16, backgroundColor: near > 0.5 ? theme.chosen : theme.chevron };
  });
  return <Animated.View style={[styles.dot, style]} />;
}

/** Which page of the first run this is. `page` can stand between two while a finger moves. */
export function PageDots({ pages = 3, page }: { pages?: number; page: SharedValue<number> | number }) {
  const still = useSharedValue(typeof page === 'number' ? page : 0);
  useEffect(() => {
    if (typeof page === 'number') still.set(withTiming(page, { duration: MS.change, easing: EASE }));
  }, [page, still]);
  return (
    <View
      accessible
      accessibilityLabel={typeof page === 'number' ? `Page ${page + 1} of ${pages}` : `${pages} pages`}
      style={styles.dots}
    >
      {Array.from({ length: pages }, (_, at) => (
        <Dot key={at} at={at} page={typeof page === 'number' ? still : page} />
      ))}
    </View>
  );
}

/** Something to type on a machine, complete. A tap anywhere copies it. */
export function Command({ command, onCopy }: { command: string; onCopy: () => void }) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`Copy the command: ${command}`}
      onPress={onCopy}
      style={({ pressed }) => [styles.command, { backgroundColor: theme.raised, opacity: pressed ? 0.85 : 1 }]}
    >
      <Text kind="logLine" style={styles.grow}>
        {command}
      </Text>
      <View style={styles.copy}>
        <Icon name="copy" color="textQuiet" />
      </View>
    </Pressable>
  );
}

/** The short code, eight places, four and four. One field lies over them and takes the keys. */
export function CodeCells({
  value,
  wrong = false,
  onChange,
}: {
  /** Without the dash. */
  value: string;
  wrong?: boolean;
  onChange: (code: string) => void;
}) {
  const theme = useTheme();
  const cell = (at: number) => {
    const next = at === value.length;
    return (
      <View
        key={at}
        style={[
          styles.cell,
          {
            backgroundColor: theme.raised,
            borderColor: wrong ? theme.critical : next ? theme.chosen : 'transparent',
          },
        ]}
      >
        {value[at] ? (
          <Text kind="figure" color={wrong ? 'critical' : 'text'} maxFontSizeMultiplier={1.2}>
            {value[at]}
          </Text>
        ) : next ? (
          <View style={[styles.cursor, { backgroundColor: theme.accent }]} />
        ) : null}
      </View>
    );
  };
  return (
    <View>
      <View style={styles.code} importantForAccessibility="no-hide-descendants">
        <View style={styles.four}>{[0, 1, 2, 3].map(cell)}</View>
        <View style={styles.four}>{[4, 5, 6, 7].map(cell)}</View>
      </View>
      <TextInput
        accessibilityLabel={wrong ? 'Code, 8 characters. This code is wrong' : 'Code, 8 characters'}
        autoCapitalize="characters"
        autoCorrect={false}
        autoFocus
        caretHidden
        maxLength={9}
        value={value}
        onChangeText={(text) => onChange(text.replace(/[^a-z0-9]/gi, '').toUpperCase().slice(0, 8))}
        style={styles.over}
      />
    </View>
  );
}

const AnimatedPath = Animated.createAnimatedComponent(Path);

/** The frame of the camera. When a code is found, it closes around it. */
/** `onCamera` is for over the picture of the camera, which can be bright or dark in either theme. */
export function Viewfinder({ found = false, onCamera = false }: { found?: boolean; onCamera?: boolean }) {
  const theme = useTheme();
  const still = useReducedMotion();
  const close = useSharedValue(found ? 1 : 0);
  useEffect(() => {
    close.set(withTiming(found ? 1 : 0, { duration: still ? 0 : MS.page, easing: EASE }));
  }, [found, still, close]);
  const corners = useAnimatedProps(() => {
    const inset = interpolate(close.get(), [0, 1], [6, 18]);
    const arm = interpolate(close.get(), [0, 1], [54, 44]);
    const bend = interpolate(close.get(), [0, 1], [28, 14]);
    const far = 288 - inset;
    // One corner, mirrored to the other three.
    const corner = (x: number, y: number, dx: number, dy: number) =>
      `M${x} ${y + dy * arm}V${y + dy * bend}Q${x} ${y} ${x + dx * bend} ${y}H${x + dx * arm}`;
    return {
      d: corner(inset, inset, 1, 1) + corner(far, inset, -1, 1) + corner(far, far, -1, -1) + corner(inset, far, 1, -1),
    };
  });
  return (
    <View accessible accessibilityLabel={found ? 'Code found' : 'Looking for a code'} accessibilityLiveRegion="polite">
      <Svg width={288} height={288}>
        {/* A dark edge, so that the white one also shows against a bright picture. */}
        {onCamera ? (
          <AnimatedPath animatedProps={corners} fill="none" stroke="#00000080" strokeWidth={8} strokeLinecap="round" />
        ) : null}
        <AnimatedPath animatedProps={corners} fill="none" stroke={onCamera ? '#ffffff' : theme.chosen} strokeWidth={4} strokeLinecap="round" />
      </Svg>
    </View>
  );
}

const AnimatedRect = Animated.createAnimatedComponent(Rect);
const AnimatedCircle = Animated.createAnimatedComponent(Circle);
const GAUGE = 176;
const STROKE = 12.5;
const PLATE = 237;

/**
 * The white plate of the code turns into the ring, the ring into the CPU of the new machine, in
 * 900 ms. It waits as a ring while there is no value. With reduced motion the ring only fades in.
 */
export function CodeBecomesGauge({ cpu, onDone }: { /** Null while the machine has not answered. */ cpu: number | null; onDone?: () => void }) {
  const theme = useTheme();
  const still = useReducedMotion();
  const step = useSharedValue(0);
  const known = cpu !== null;
  const done = useEffectEvent(() => onDone?.());
  useEffect(() => {
    if (!known) {
      step.set(still ? 0.5 : withTiming(0.5, { duration: MS.arrive / 2, easing: EASE }));
      return;
    }
    step.set(still ? 1 : withTiming(1, { duration: MS.arrive, easing: EASE }));
    const timer = setTimeout(done, still ? MS.fade : MS.arrive);
    return () => clearTimeout(timer);
  }, [known, still, step]);
  const middle = PLATE / 2;
  const ring = GAUGE / 2 - STROKE / 2;
  const around = 2 * Math.PI * ring;
  // The square becomes a circle in the first half, then the load fills the ring.
  const shape = useDerivedValue(() => Math.min(1, step.get() * 2));
  const plate = useAnimatedProps(() => {
    const side = interpolate(shape.value, [0, 1], [PLATE, GAUGE - STROKE]);
    return {
      x: middle - side / 2,
      y: middle - side / 2,
      width: side,
      height: side,
      rx: interpolate(shape.value, [0, 1], [16, side / 2]),
      fillOpacity: 1 - shape.value,
    };
  });
  const load = useAnimatedProps(() => ({
    strokeDasharray: [Math.max(0, step.get() * 2 - 1) * ((cpu ?? 0) / 100) * around, around],
    strokeOpacity: step.get() > 0.5 ? 1 : 0,
  }));
  const number = useAnimatedStyle(() => ({ opacity: Math.max(0, step.get() * 2 - 1) }));
  return (
    <View
      accessible
      accessibilityLabel={known ? `CPU ${Math.round(cpu)} percent` : 'Pairing'}
      accessibilityLiveRegion="polite"
      style={styles.gauge}
    >
      <Svg width={PLATE} height={PLATE}>
        <AnimatedRect animatedProps={plate} fill={theme.chosen} stroke={theme.track} strokeWidth={STROKE} />
        <AnimatedCircle
          animatedProps={load}
          cx={middle}
          cy={middle}
          r={ring}
          fill="none"
          stroke={theme.accent}
          strokeWidth={STROKE}
          strokeLinecap="round"
          transform={`rotate(-90 ${middle} ${middle})`}
        />
      </Svg>
      <Animated.View style={[styles.number, number]}>
        <Text kind="number" maxFontSizeMultiplier={1.2}>
          {known ? Math.round(cpu) : ''}
        </Text>
      </Animated.View>
    </View>
  );
}

const styles = StyleSheet.create({
  grow: { flex: 1 },
  dots: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  dot: { height: 8, borderRadius: 4 },
  command: { minHeight: 56, borderRadius: radius.card, flexDirection: 'row', alignItems: 'center', gap: 8, paddingVertical: 8, paddingLeft: space.margin, paddingRight: 8 },
  copy: { width: 40, height: 40, alignItems: 'center', justifyContent: 'center' },
  code: { flexDirection: 'row', justifyContent: 'space-between', gap: space.margin },
  four: { flex: 1, flexDirection: 'row', gap: 6 },
  cell: { flex: 1, minHeight: 52, borderRadius: radius.mark, borderWidth: 1.5, alignItems: 'center', justifyContent: 'center' },
  cursor: { width: 2, height: 24, borderRadius: 1 },
  over: { position: 'absolute', left: 0, right: 0, top: 0, bottom: 0, opacity: 0 },
  gauge: { width: PLATE, height: PLATE },
  number: { position: 'absolute', left: 0, right: 0, top: 0, bottom: 0, alignItems: 'center', justifyContent: 'center' },
});
