// The fold of a page: what stands in a <Stage> stays where it is while the page scrolls, and the sheet
// after it slides up over it. The scrolling is the system's own. Only the stage is held, on the UI thread.
import { createContext, use, useLayoutEffect, useRef, useState, type ComponentProps, type ComponentRef, type PropsWithChildren, type RefObject } from 'react';
import type { View } from 'react-native';
import Animated, {
  useAnimatedReaction,
  useAnimatedRef,
  useAnimatedStyle,
  useDerivedValue,
  useScrollOffset,
  useSharedValue,
  type SharedValue,
} from 'react-native-reanimated';
import { scheduleOnRN } from 'react-native-worklets';

type ViewRef = ComponentRef<typeof View>;

/** How far the page is scrolled, and how high what is seen of it is. */
const Scrolled = createContext<{ offset: SharedValue<number>; room: SharedValue<number> } | null>(null);
/** The stage around something, and how far it is moved down to stay where it was. */
const Staged = createContext<{ ref: RefObject<ViewRef | null>; height: number; held: SharedValue<number> } | null>(null);

/** The scroll view of a page, which a <Stage> in it can fold under. */
export function FoldingScroll({ children, ...props }: ComponentProps<typeof Animated.ScrollView>) {
  const ref = useAnimatedRef<Animated.ScrollView>();
  const offset = useScrollOffset(ref);
  const room = useSharedValue(0);
  return (
    <Scrolled value={{ offset, room }}>
      <Animated.ScrollView {...props} ref={ref} onLayout={({ nativeEvent }) => room.set(nativeEvent.layout.height)}>
        {children}
      </Animated.ScrollView>
    </Scrolled>
  );
}

/**
 * The first thing on a page. What follows it needs a ground of its own, such as a <Sheet>, which
 * covers it and takes the touches there.
 */
export function Stage({ children }: PropsWithChildren) {
  const { offset, room } = use(Scrolled)!;
  const ref = useRef<ViewRef>(null);
  const [height, setHeight] = useState(0);
  // A stage higher than the screen first scrolls until its foot is seen, and stays then.
  const held = useDerivedValue(() => Math.max(0, offset.get() - Math.max(0, height - room.get())));
  const stays = useAnimatedStyle(() => ({ transform: [{ translateY: held.get() }] }));
  return (
    <Staged value={{ ref, height, held }}>
      <Animated.View ref={ref} collapsable={false} onLayout={({ nativeEvent }) => setHeight(nativeEvent.layout.height)} style={stays}>
        {children}
      </Animated.View>
    </Staged>
  );
}

/** Whether the sheet lies over all of `ref`, so that nobody needs to draw it. */
export function useCovered(ref: RefObject<ViewRef | null>): boolean {
  const stage = use(Staged);
  const height = stage?.height ?? 0;
  // Alone, because the stage around it cannot go into a worklet.
  const held = stage?.held;
  const [top, setTop] = useState(0);
  const [covered, setCovered] = useState(false);
  useLayoutEffect(() => {
    if (height) ref.current?.measureLayout(stage!.ref.current!, (_, y) => setTop(y));
    // Where it stands in the stage only changes with the height of the stage.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [height]);
  useAnimatedReaction(
    // The sheet begins where the stage ends.
    () => height > 0 && held!.get() >= height - top,
    (now, before) => {
      if (now !== before) scheduleOnRN(setCovered, now);
    },
  );
  return covered;
}
