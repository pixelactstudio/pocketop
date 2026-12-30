// The top of every screen, the tabs of a machine, and what belongs to them.
import { useIsFocused } from 'expo-router';
import { use, useEffect, type ReactNode } from 'react';
import { Pressable, StyleSheet, TextInput, useWindowDimensions, View } from 'react-native';
import Animated, { useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useIsHeld } from '../held.ts';
import { useAwake } from './awake.ts';
import { Icon, type IconName } from './icon.tsx';
import { EASE, useReducedMotion } from './motion.ts';
import { PaneWidth, RAIL } from './panes.ts';
import { Text } from './text.tsx';
import { space, type, useTheme } from './theme.ts';
import { isAway } from './touched.ts';

export type Live = 'live' | 'connecting' | 'offline' | 'refused' | 'paused' | 'recorded';

const WORDS = { live: 'Live', connecting: 'Connecting', offline: 'Offline', refused: 'Refused', paused: 'Paused' };

/** A ring that leaves the dot of live values every two seconds. It rests while nobody touches the app. */
function Pulse() {
  const theme = useTheme();
  const gone = useSharedValue(1);
  // Screens underneath stay mounted.
  const focused = useIsFocused();
  useEffect(() => {
    if (!focused) return;
    const beat = () => {
      if (isAway()) return;
      gone.set(0);
      gone.set(withTiming(1, { duration: 1200, easing: EASE }));
    };
    beat();
    const timer = setInterval(beat, 2000);
    return () => clearInterval(timer);
  }, [focused, gone]);
  const ring = useAnimatedStyle(() => ({ opacity: 0.6 * (1 - gone.get()), transform: [{ scale: 1 + 1.5 * gone.get() }] }));
  return <Animated.View style={[styles.dot, styles.pulse, { backgroundColor: theme.live }, ring]} />;
}

/** Says that the values are read this second, or from when they are. */
export function LiveMark({
  state: given,
  time,
  onHold,
}: {
  state: Live;
  /** With `recorded`, such as "03:12". */
  time?: string;
  onHold?: () => void;
}) {
  const theme = useTheme();
  const still = useReducedMotion();
  const state = useIsHeld() && given === 'live' ? 'paused' : given;
  useAwake(given === 'live');
  const hold = state === 'live' ? onHold : undefined;
  const word = state === 'recorded' ? (time ?? '') : WORDS[state];
  return (
    <Pressable
      accessible
      accessibilityRole="text"
      onLongPress={hold}
      // Else a screen reader says that a tap does something.
      focusable={hold !== undefined}
      accessibilityLabel={
        state === 'live'
          ? 'Live, the values of this second'
          : state === 'recorded'
            ? `Recorded values from ${word}`
            : word
      }
      accessibilityLiveRegion="polite"
      style={styles.live}
    >
      {state === 'recorded' ? (
        <Icon name="history" size={18} color="textQuiet" />
      ) : (
        <View>
          {state === 'live' && !still ? <Pulse /> : null}
          <View
            style={[
              styles.dot,
              state === 'connecting'
                ? { borderWidth: 1.5, borderColor: theme.textFaint }
                : { backgroundColor: theme[state === 'live' ? 'live' : 'textFaint'] },
            ]}
          />
        </View>
      )}
      <Text kind="textMedium" color="textQuiet">
        {word}
      </Text>
    </Pressable>
  );
}

export function TopBar({
  title,
  sub,
  start = false,
  onBack,
  onSwitch,
  onHoldTitle,
  live,
  onHoldLive,
  time,
  search,
  actions,
  toggle,
}: {
  title?: string;
  /** The machine, beside the title of a page. */
  sub?: string;
  /** The list of machines, with its large title. */
  start?: boolean;
  onBack?: () => void;
  /** The name of the machine opens the switcher. */
  onSwitch?: () => void;
  onHoldTitle?: () => void;
  live?: Live;
  onHoldLive?: () => void;
  time?: string;
  /** The title becomes a field. */
  search?: { label: string; value: string; onChange: (text: string) => void };
  /** Icon buttons at the right. */
  actions?: ReactNode;
  /** The switch of a rule, at the right. */
  toggle?: ReactNode;
}) {
  const theme = useTheme();
  const { top } = useSafeAreaInsets();
  const pane = use(PaneWidth);
  const titleKind = start ? 'title' : 'bar';
  // With large system text a title takes one more line and the machine stands below it, uncut.
  const large = useWindowDimensions().fontScale > 1.15;
  const lines = large ? 2 : 1;
  return (
    <View style={{ paddingTop: top, backgroundColor: theme.stage }}>
      <View
        style={[
          styles.bar,
          (start || search) && styles.tall,
          // A pane can end at the fold, which nothing to tap comes closer to than 16.
          { paddingLeft: start || !onBack ? 16 : 4, paddingRight: actions && pane === null ? 12 : 16 },
          search && styles.searching,
        ]}
      >
        {onBack ? (
          <Pressable accessibilityRole="button" accessibilityLabel="Back" onPress={onBack} style={styles.back}>
            <Icon name="back" size={24} />
          </Pressable>
        ) : null}
        {search ? (
          <View style={[styles.field, { backgroundColor: theme.sheet }]}>
            <TextInput
              accessibilityLabel={search.label}
              autoFocus
              autoCapitalize="none"
              autoCorrect={false}
              returnKeyType="search"
              value={search.value}
              onChangeText={search.onChange}
              placeholder={search.label}
              placeholderTextColor={theme.textQuiet}
              cursorColor={theme.accent}
              selectionColor={theme.accent}
              style={[type.paragraph, styles.input, { color: theme.text }]}
            />
            {search.value ? (
              <Pressable
                accessibilityRole="button"
                accessibilityLabel="Clear the search"
                onPress={() => search.onChange('')}
                hitSlop={2}
                style={styles.clear}
              >
                <Icon name="close" color="textQuiet" />
              </Pressable>
            ) : null}
          </View>
        ) : onSwitch ? (
          <View style={styles.grow}>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={`${title}, switch machine`}
              onPress={onSwitch}
              style={styles.switcher}
            >
              <Text kind="bar" numberOfLines={lines} ellipsizeMode={lines === 1 ? 'middle' : undefined} style={styles.shrink}>
                {title}
              </Text>
              <Icon name="unfold" color="textQuiet" />
            </Pressable>
          </View>
        ) : (
          <View style={[styles.words, !start && styles.beside, large && styles.stacked]}>
            <Text
              kind={titleKind}
              accessibilityRole="header"
              numberOfLines={lines}
              ellipsizeMode={lines === 1 ? 'middle' : undefined}
              onLongPress={onHoldTitle}
              // Without the grey of a pressed text, which would tell it.
              suppressHighlighting
              style={styles.shrink}
            >
              {title}
            </Text>
            {sub ? (
              <Text kind="rowName" color="textQuiet" numberOfLines={1} ellipsizeMode="middle" style={!large && styles.second}>
                {sub}
              </Text>
            ) : null}
          </View>
        )}
        {live ? (
          <View style={actions ? styles.liveBeside : undefined}>
            <LiveMark state={live} time={time} onHold={onHoldLive} />
          </View>
        ) : null}
        {actions}
        {toggle}
      </View>
    </View>
  );
}

/** How many alerts fire, in the colour of the worst one. */
export function Count({ count, critical = false }: { count: number; critical?: boolean }) {
  const theme = useTheme();
  return (
    <View style={[styles.count, { backgroundColor: critical ? theme.badgeCritical : theme.badgeWarning }]}>
      <Text kind="smallMedium" color={critical ? 'onBadgeCritical' : 'onBadgeWarning'} maxFontSizeMultiplier={1.2}>
        {count}
      </Text>
    </View>
  );
}

const TABS = [
  { value: 'overview', label: 'Overview', icon: 'overview' },
  { value: 'history', label: 'History', icon: 'history' },
  { value: 'running', label: 'Running', icon: 'running' },
  { value: 'alerts', label: 'Alerts', icon: 'bell' },
] satisfies { value: string; label: string; icon: IconName }[];

export type Tab = 'overview' | 'history' | 'running' | 'alerts';

/** The four pages of a machine. A tab changes at once. */
export function Tabs({
  value,
  alerts,
  onChange,
  rail = false,
}: {
  value: Tab;
  /** One above the other at the left, where the window is low. */
  rail?: boolean;
  /** How many fire, and whether one of them is critical. */
  alerts?: { count: number; critical: boolean };
  onChange: (tab: Tab) => void;
}) {
  const theme = useTheme();
  const { bottom, left } = useSafeAreaInsets();
  return (
    <View
      accessibilityRole="tablist"
      style={[
        rail ? [styles.rail, { width: RAIL + left, paddingLeft: left }] : [styles.tabs, { paddingBottom: bottom }],
        { backgroundColor: theme.sheet },
      ]}
    >
      <View style={[rail ? styles.side : styles.edge, { backgroundColor: theme.line }]} />
      {TABS.map((tab) => {
        const chosen = tab.value === value;
        const fire = tab.value === 'alerts' && alerts?.count ? alerts : undefined;
        return (
          <Pressable
            key={tab.value}
            accessibilityRole="tab"
            accessibilityState={{ selected: chosen }}
            accessibilityLabel={
              fire ? `${tab.label}, ${fire.count} firing${fire.critical ? ', one is critical' : ''}` : tab.label
            }
            onPress={() => onChange(tab.value as Tab)}
            style={rail ? styles.below : styles.tab}
          >
            <View style={styles.sign}>
              <Icon name={tab.icon} size={24} color={chosen ? 'text' : 'textFaint'} />
              {fire ? (
                <View style={styles.badge}>
                  <Count count={fire.count} critical={fire.critical} />
                </View>
              ) : null}
            </View>
            <Text kind="smallMedium" color={chosen ? 'text' : 'textFaint'} numberOfLines={1} maxFontSizeMultiplier={1.3}>
              {tab.label}
            </Text>
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  bar: { minHeight: 56, flexDirection: 'row', alignItems: 'center' },
  tall: { minHeight: 64 },
  searching: { gap: 4 },
  back: { width: 48, height: 48, alignItems: 'center', justifyContent: 'center' },
  words: { flex: 1, flexDirection: 'row', alignItems: 'baseline', gap: 8 },
  stacked: { flexDirection: 'column', alignItems: 'flex-start', gap: 0, paddingVertical: 6 },
  beside: { paddingLeft: 4 },
  grow: { flex: 1, flexDirection: 'row' },
  shrink: { flexShrink: 1 },
  // Gives way before the title does, but a short machine name stays whole.
  second: { flexShrink: 4, minWidth: 76 },
  switcher: { minHeight: 48, flexShrink: 1, flexDirection: 'row', alignItems: 'center', gap: 4, paddingLeft: 4, paddingRight: 8 },
  field: { flex: 1, minHeight: 44, borderRadius: 22, flexDirection: 'row', alignItems: 'center', paddingLeft: 18, paddingRight: 4 },
  input: { flex: 1, padding: 0 },
  clear: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  live: { minHeight: 48, flexDirection: 'row', alignItems: 'center', gap: 6 },
  liveBeside: { paddingRight: 8 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  pulse: { position: 'absolute' },
  count: { minWidth: 16, minHeight: 16, borderRadius: 8, paddingHorizontal: 4.5, alignItems: 'center', justifyContent: 'center' },
  tabs: { flexDirection: 'row', paddingHorizontal: 8, minHeight: 80 },
  edge: { position: 'absolute', left: 0, right: 0, top: 0, height: 1 },
  tab: { flex: 1, minHeight: 56, alignItems: 'center', justifyContent: 'center', gap: 4 },
  rail: { justifyContent: 'center', gap: space.mark },
  side: { position: 'absolute', top: 0, bottom: 0, right: 0, width: 1 },
  below: { minHeight: 56, alignItems: 'center', justifyContent: 'center', gap: 4 },
  sign: { width: 32, height: 24, alignItems: 'center' },
  badge: { position: 'absolute', left: 18, top: -3 },
});
