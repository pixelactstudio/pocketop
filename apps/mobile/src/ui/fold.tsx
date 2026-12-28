// What a page has scrolled out of sight, so that nobody draws it. The page scrolls as one, by the
// system's own scrolling.
import { createContext, use, useLayoutEffect, useRef, useState, type ComponentProps, type ComponentRef, type PropsWithChildren, type RefObject } from 'react';
import { View } from 'react-native';
import Animated, { useAnimatedReaction, useAnimatedRef, useScrollOffset, type SharedValue } from 'react-native-reanimated';
import { scheduleOnRN } from 'react-native-worklets';

import { Pull } from './pull.tsx';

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

/** The first thing on a page, with its numbers and graphs. A direct child of the scroll content, as its place counts from there. */
export function Stage({ children }: PropsWithChildren) {
  const ref = useRef<ViewRef>(null);
  const [{ y, height }, setPlace] = useState({ y: 0, height: 0 });
  return (
    <Staged value={{ ref, y, height }}>
      <View ref={ref} collapsable={false} onLayout={({ nativeEvent }) => setPlace(nativeEvent.layout)}>
        {children}
      </View>
    </Staged>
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
