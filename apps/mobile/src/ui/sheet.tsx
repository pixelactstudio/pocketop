// The lighter sheet that holds the lists, and the sheet that opens over a page.
import { use, useEffect, useState, type PropsWithChildren, type ReactNode } from 'react';
import { KeyboardAvoidingView, Modal, Pressable, ScrollView as Pane, StyleSheet, View, type StyleProp, type ViewStyle } from 'react-native';
import { Gesture, GestureDetector, GestureHandlerRootView, ScrollView } from 'react-native-gesture-handler';
import Animated, { useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { scheduleOnRN } from 'react-native-worklets';

import { useLocked } from '../locking.ts';
import { Button } from './button.tsx';
import { Beside } from './choosing.ts';
import { EASE, MS, useReducedMotion } from './motion.ts';
import { Covered, Panes, PaneWidth, Rail } from './panes.ts';
import { Text } from './text.tsx';
import { radius, space, useTheme } from './theme.ts';

/**
 * Holds the lists and reaches to the lower edge. Groups in it stand 32 apart. Beside a stage, or below
 * the fold of one, it scrolls by itself.
 */
export function Sheet({
  tabs = false,
  style,
  children,
}: PropsWithChildren<{ /** Leaves room for the tabs that lie over it. */ tabs?: boolean; style?: StyleProp<ViewStyle> }>) {
  const theme = useTheme();
  const { bottom } = useSafeAreaInsets();
  const rail = use(Rail);
  // A page beside the list of a tab lies under the tabs too.
  const beside = use(Beside) !== null;
  const under = (beside && use(Covered) > 0) || (tabs && !rail);
  const page = use(Panes);
  const split = page?.split ?? null;
  const scrolls = page?.scrolls === true;
  const room = use(PaneWidth);
  // What is about its content moves with that into the scroll view.
  const {
    gap = space.groups,
    paddingTop = 12,
    paddingBottom = under ? 88 + bottom : Math.max(space.stage, bottom),
    ...box
  } = StyleSheet.flatten(style) ?? {};
  const inside = { gap, paddingTop, paddingBottom };
  return (
    <View
      style={[
        styles.sheet,
        { backgroundColor: theme.sheet },
        box,
        !scrolls && inside,
        split && (split.table ? styles.below : [styles.beside, { left: split.at }]),
      ]}
    >
      {scrolls ? (
        // There on one page too, so that nothing in it starts anew when the phone is unfolded.
        <Pane
          scrollEnabled={split !== null}
          nestedScrollEnabled={split !== null}
          keyboardShouldPersistTaps="handled"
          contentContainerStyle={[styles.grow, inside]}
        >
          <PaneWidth value={split ? (split.table ? split.width : split.right) : room}>{children}</PaneWidth>
        </Pane>
      ) : (
        children
      )}
    </View>
  );
}

/** Two columns, for a sheet that is as wide as two pages. */
export function Halves({ left, right }: { left: ReactNode; right: ReactNode }) {
  return (
    <View style={styles.halves}>
      <View style={styles.half}>{left}</View>
      <View style={styles.half}>{right}</View>
    </View>
  );
}

/**
 * Opens over a page, which stays below a veil: for a choice, a menu or a question. Closed by a pull
 * down, a tap on the veil or back.
 */
export function SheetOverPage({
  visible,
  title,
  sub,
  onClose,
  children,
}: PropsWithChildren<{ visible: boolean; title: string; sub?: string; onClose: () => void }>) {
  // One that opens by itself waits until the app is unlocked, because it would lie above the lock.
  const locked = useLocked();
  // Stays until it has left the screen.
  const [shown, setShown] = useState(visible && !locked);
  if (visible && !locked && !shown) setShown(true);
  return (
    <Modal transparent statusBarTranslucent navigationBarTranslucent visible={shown} onRequestClose={onClose}>
      <GestureHandlerRootView style={styles.fill}>
        <Moving visible={visible} title={title} sub={sub} onClose={onClose} onGone={() => setShown(false)}>
          {children}
        </Moving>
      </GestureHandlerRootView>
    </Modal>
  );
}

function Moving({
  visible,
  title,
  sub,
  onClose,
  onGone,
  children,
}: PropsWithChildren<{ visible: boolean; title: string; sub?: string; onClose: () => void; onGone: () => void }>) {
  const theme = useTheme();
  const still = useReducedMotion();
  const insets = useSafeAreaInsets();
  const [height, setHeight] = useState(0);
  const [room, setRoom] = useState(0);
  const [needs, setNeeds] = useState(0);
  const scrolls = needs > room + 1;
  /** 0 is away, 1 is open. */
  const open = useSharedValue(0);
  const pull = useSharedValue(0);

  useEffect(() => {
    if (!height) return;
    const duration = still ? MS.fade : visible ? MS.sheetIn : MS.sheetOut;
    if (visible) pull.set(0);
    open.set(withTiming(visible ? 1 : 0, { duration, easing: EASE }, (done) => {
      if (done && !visible) scheduleOnRN(onGone);
    }));
    // onGone is new on every render, and only the change of `visible` moves the sheet.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [visible, height, still]);

  const veil = useAnimatedStyle(() => ({ opacity: open.get() }));
  const sheet = useAnimatedStyle(() =>
    still
      ? { opacity: open.get(), transform: [{ translateY: 0 }] }
      : { opacity: height ? 1 : 0, transform: [{ translateY: (1 - open.get()) * height + pull.get() }] },
  );

  const drag = Gesture.Pan()
    .activeOffsetY(10)
    .onUpdate(({ translationY }) => {
      pull.set(Math.max(0, translationY));
    })
    .onEnd(({ translationY, velocityY }) => {
      if (translationY > height / 3 || velocityY > 800) scheduleOnRN(onClose);
      else pull.set(withTiming(0, { duration: MS.change, easing: EASE }));
    });

  const head = (
    <View accessible accessibilityRole="header">
      <View style={styles.grip}>
        <View style={[styles.line, { backgroundColor: theme.track }]} />
      </View>
      <View style={styles.head}>
        <Text kind="bar" numberOfLines={2}>
          {title}
        </Text>
        {sub ? (
          <Text color="textQuiet" numberOfLines={1}>
            {sub}
          </Text>
        ) : null}
      </View>
    </View>
  );
  const all = (
    <Animated.View
      accessibilityViewIsModal
      onLayout={({ nativeEvent }) => setHeight(nativeEvent.layout.height)}
      style={[
        styles.over,
        { backgroundColor: theme.sheet, maxHeight: '90%', paddingBottom: Math.max(36, insets.bottom + 12) },
        sheet,
      ]}
    >
      {scrolls ? <GestureDetector gesture={drag}>{head}</GestureDetector> : head}
      <ScrollView
        style={styles.shrink}
        keyboardShouldPersistTaps="handled"
        scrollEnabled={scrolls}
        onLayout={({ nativeEvent }) => setRoom(nativeEvent.layout.height)}
        onContentSizeChange={(_, content) => setNeeds(content)}
      >
        {children}
      </ScrollView>
    </Animated.View>
  );

  return (
    <KeyboardAvoidingView
      behavior="padding"
      style={styles.end}
      // While it leaves, a second tap must not do again what the first one did.
      pointerEvents={visible ? 'auto' : 'none'}
      importantForAccessibility={visible ? 'auto' : 'no-hide-descendants'}
    >
      <Animated.View style={[StyleSheet.absoluteFill, { backgroundColor: theme.veil }, veil]}>
        <Pressable accessibilityRole="button" accessibilityLabel="Close" onPress={onClose} style={styles.fill} />
      </Animated.View>
      {scrolls ? all : <GestureDetector gesture={drag}>{all}</GestureDetector>}
    </KeyboardAvoidingView>
  );
}

/** What stands in the sheet that asks before something ends or restarts, and what came back. */
export function Question({
  text,
  action,
  cancel = 'Cancel',
  onCancel,
}: {
  text: string;
  /** Missing when the machine has answered that it did not work. */
  action?: {
    label: string;
    /** `danger` when something is lost, `main` when the thing comes back. */
    kind: 'danger' | 'main';
    working?: boolean;
    onPress: () => void;
  };
  cancel?: string;
  onCancel: () => void;
}) {
  return (
    <View style={styles.question}>
      <Text kind="paragraph" color="textQuiet" accessibilityLiveRegion="polite">
        {text}
      </Text>
      <View style={styles.buttons}>
        {action ? <Button {...action} /> : null}
        <Button label={cancel} kind="quiet" onPress={onCancel} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  sheet: { flexGrow: 1, minHeight: 120, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
  grow: { flexGrow: 1 },
  beside: { position: 'absolute', top: 0, right: 0, bottom: 0, marginTop: 0, overflow: 'hidden' },
  below: { flex: 1, flexBasis: 0, flexShrink: 1, marginTop: 0, overflow: 'hidden' },
  halves: { flexDirection: 'row' },
  half: { flex: 1, gap: space.groups },
  fill: { flex: 1 },
  end: { flex: 1, justifyContent: 'flex-end' },
  over: { borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
  grip: { height: 24, paddingTop: 10, alignItems: 'center' },
  line: { width: 36, height: 4, borderRadius: 2 },
  head: { paddingTop: 4, paddingHorizontal: space.margin, paddingBottom: 12, gap: 2 },
  shrink: { flexGrow: 0, flexShrink: 1 },
  question: { paddingHorizontal: space.margin, gap: 24 },
  buttons: { gap: 8 },
});
