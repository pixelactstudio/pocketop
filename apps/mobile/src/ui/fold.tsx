// The stage of a page, and what of it is scrolled out of sight, so that nobody draws it. On one page
// the whole page scrolls, by the system's own scrolling. On two, the stage scrolls by itself.
import { createContext, use, useLayoutEffect, useRef, useState, type ComponentProps, type ComponentRef, type PropsWithChildren, type ReactNode, type RefObject } from 'react';
import { ScrollView, StyleSheet, View } from 'react-native';
import Animated, { useAnimatedReaction, useAnimatedRef, useScrollOffset, type SharedValue } from 'react-native-reanimated';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { scheduleOnRN } from 'react-native-worklets';

import { Covered, Grows, Panes, PaneWidth } from './panes.ts';
import { Pull } from './pull.tsx';
import { space } from './theme.ts';

type ViewRef = ComponentRef<typeof View>;

/** How far the page is scrolled. */
const Scrolled = createContext<SharedValue<number> | null>(null);
/** The stage around something, and where it is on the page. */
const Staged = createContext<{ ref: RefObject<ViewRef | null>; y: number; height: number } | null>(null);

/** The scroll view of a page, which tells what in a <Stage> of it is scrolled away. */
export function FoldingScroll({ children, ...props }: ComponentProps<typeof Animated.ScrollView>) {
  const ref = useAnimatedRef<Animated.ScrollView>();
  const offset = useScrollOffset(ref);
  return (
    <Scrolled value={offset}>
      <Animated.ScrollView refreshControl={use(Pull)} {...props} ref={ref}>
        {children}
      </Animated.ScrollView>
    </Scrolled>
  );
}

/** The smallest graph beside a sheet, and the smallest above the fold of a phone on a table. */
const LEAST_GRAPH = 176;
const LEAST_ON_TABLE = 80;

/**
 * The first thing on a page, with its numbers and graphs. A direct child of the scroll content, as its
 * place counts from there. `before` and `after` stand around them, and on a table below the fold.
 */
export function Stage({ children, before, after }: PropsWithChildren<{ before?: ReactNode; after?: ReactNode }>) {
  const ref = useRef<ViewRef>(null);
  const [{ y, height }, setPlace] = useState({ y: 0, height: 0 });
  const page = use(Panes);
  const split = page?.split ?? null;
  const table = split?.table === true;
  const covered = use(Covered);
  const room = use(PaneWidth);
  const { bottom } = useSafeAreaInsets();
  const add = page?.addStage;
  useLayoutEffect(() => add?.(), [add]);
  return (
    <>
      <Staged value={{ ref, y, height }}>
        <View
          ref={ref}
          collapsable={false}
          onLayout={({ nativeEvent }) => setPlace(nativeEvent.layout)}
          style={split && (split.table ? { height: split.upper, marginBottom: split.hinge } : styles.fill)}
        >
          {/* There on one page too, so that nothing in it starts anew when the phone is unfolded. In a pane it
              is always 1 longer than the pane: a page that cannot scroll takes a swipe on its big button for a tap. */}
          <ScrollView
            scrollEnabled={split !== null}
            nestedScrollEnabled={split !== null}
            keyboardShouldPersistTaps="handled"
            showsVerticalScrollIndicator={false}
            contentContainerStyle={split && [styles.grow, { minHeight: height + 1, paddingBottom: split.table ? space.margin : covered || bottom }]}
          >
            <Grows value={split && (split.table ? LEAST_ON_TABLE : LEAST_GRAPH)}>
              <PaneWidth value={split ? (split.table ? split.width : split.left) : room}>
                {table ? null : before}
                {children}
                {table ? null : after}
              </PaneWidth>
            </Grows>
          </ScrollView>
        </View>
      </Staged>
      {table ? (
        <>
          {before}
          {after}
        </>
      ) : null}
    </>
  );
}

/** Whether all of `ref` is scrolled past the top of the page. */
export function useScrolledOff(ref: RefObject<ViewRef | null>): boolean {
  const offset = use(Scrolled);
  const stage = use(Staged);
  const height = stage?.height ?? 0;
  const [foot, setFoot] = useState(Infinity);
  const [off, setOff] = useState(false);
  useLayoutEffect(() => {
    if (height) ref.current?.measureLayout(stage!.ref.current!, (_, top, __, own) => setFoot(top + own));
    // Where it stands in the stage only changes with the height of the stage.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [height]);
  const end = (stage?.y ?? 0) + foot;
  useAnimatedReaction(
    () => offset !== null && offset.get() >= end,
    (now, before) => {
      if (now !== before) scheduleOnRN(setOff, now);
    },
  );
  return off;
}

const styles = StyleSheet.create({ fill: { flex: 1 }, grow: { flexGrow: 1 } });
