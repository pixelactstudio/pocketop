// Holding a row lifts it, and it can be dragged to another place. Held and let go where it was, it
// opens its menu as before.
import { createContext, use, useEffect, useRef, useState, useSyncExternalStore, type ComponentProps, type ComponentRef, type PropsWithChildren } from 'react';
import { StyleSheet, View, type FlatList as NativeList, type LayoutChangeEvent } from 'react-native';
import { GestureDetector, usePanGesture } from 'react-native-gesture-handler';
import Animated from 'react-native-reanimated';

import { slotAt } from '@pocketop/client/order.ts';
import { MS, useReducedMotion } from './motion.ts';
import { useTheme } from './theme.ts';

/** Shorter than the long press of a row, which this takes the place of. */
const HOLD_MS = 350;
/** Less movement than this is a finger that rests. */
const SLOP = 8;
/** This near to the top or the bottom of the list, it scrolls. */
const EDGE = 80;
const STEP = 10;
const FRAME_MS = 16;

type Drag = { id: string; from: number; to: number; dy: number; height: number; order: string };

/**
 * Where the rows stand during a drag. A store of React's, and not of Reanimated, so that the offsets
 * end in the same commit as the new order begins. Otherwise a frame shows both, and it flickers.
 */
function dragStore() {
  let drag: Drag | null = null;
  const listeners = new Set<() => void>();
  return {
    get: () => drag,
    set: (next: Drag | null) => {
      drag = next;
      for (const listener of listeners) listener();
    },
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

export function useReorder({
  ids,
  onLift,
  onMove,
  onHold,
}: {
  /** As they stand in the list. */
  ids: string[];
  onLift: () => void;
  onMove: (id: string, target: string) => void;
  onHold: (id: string) => void;
}) {
  const [drag] = useState(dragStore);
  const lifted = useSyncExternalStore(drag.subscribe, () => drag.get()?.id ?? null);
  const order = ids.join();
  const list = useRef<NativeList<any>>(null);
  const frame = useRef<ComponentRef<typeof View>>(null);
  const heights = useRef(new Map<string, number>());
  const scroll = useRef({ offset: 0, content: 0, view: 0 });
  const held = useRef<{
    id: string;
    ids: string[];
    startY: number;
    y: number;
    startOffset: number;
    top: number;
    moved: boolean;
    timer: ReturnType<typeof setInterval>;
  } | null>(null);

  const follow = () => {
    const now = held.current;
    if (!now) return;
    const from = now.ids.indexOf(now.id);
    const all = now.ids.map((id) => heights.current.get(id) ?? heights.current.get(now.id) ?? 0);
    const dy = now.y - now.startY + scroll.current.offset - now.startOffset;
    now.moved ||= Math.abs(dy) > SLOP;
    drag.set({ id: now.id, from, to: slotAt(all, from, dy), dy, height: all[from]!, order: now.ids.join() });
  };

  // shortcut: a fixed speed. Make it grow towards the edge if long lists feel slow.
  const atEdge = () => {
    const now = held.current;
    const { offset, content, view } = scroll.current;
    if (!now || !now.moved || !now.top) return;
    const step = now.y < now.top + EDGE ? -STEP : now.y > now.top + view - EDGE ? STEP : 0;
    const next = Math.max(0, Math.min(content - view, offset + step));
    if (step === 0 || next === offset) return;
    scroll.current.offset = next;
    list.current?.scrollToOffset({ offset: next, animated: false });
    follow();
  };

  const lift = (id: string, y: number) => {
    const timer = setInterval(atEdge, FRAME_MS);
    held.current = { id, ids, startY: y, y, startOffset: scroll.current.offset, top: 0, moved: false, timer };
    frame.current?.measureInWindow((_, top) => {
      if (held.current) held.current.top = top;
    });
    follow();
    onLift();
  };

  const moveTo = (y: number) => {
    if (!held.current) return;
    held.current.y = y;
    follow();
  };

  const drop = (canceled: boolean) => {
    const now = held.current;
    if (!now) return;
    clearInterval(now.timer);
    held.current = null;
    const to = drag.get()?.to;
    const target = to === undefined ? undefined : now.ids[to];
    // Both in one go, without anything that waits between them.
    drag.set(null);
    if (!canceled && target && target !== now.id) onMove(now.id, target);
    if (!canceled && !now.moved) onHold(now.id);
  };

  useEffect(() => () => clearInterval(held.current?.timer), []);

  return {
    list,
    frame,
    drag,
    lifted,
    order,
    lift,
    moveTo,
    drop,
    measured: (id: string, height: number) => void heights.current.set(id, height),
    scrolled: (offset: number) => void (scroll.current.offset = offset),
    sized: (_: number, height: number) => void (scroll.current.content = height),
    laidOut: ({ nativeEvent }: LayoutChangeEvent) => void (scroll.current.view = nativeEvent.layout.height),
  };
}

export type Reorder = Omit<ReturnType<typeof useReorder>, 'list' | 'frame'>;

/** Says which cell of the list lies above the others. */
const Above = createContext<(above: boolean) => void>(() => {});

type Cell = Omit<ComponentProps<typeof View>, 'children'> & PropsWithChildren;

/** For `CellRendererComponent` of the list: the lifted row must not slide below its neighbors. */
export function DragCell({ children, style, onLayout, onFocusCapture }: Cell) {
  const [above, setAbove] = useState(false);
  return (
    // Not `zIndex`: a change of it moves the native view, which ends the touch on it.
    <View collapsable={false} style={[style, above && styles.above]} onLayout={onLayout} {...{ onFocusCapture }}>
      <Above value={setAbove}>{children}</Above>
    </View>
  );
}

export function Draggable({
  reorder,
  id,
  index,
  enabled,
  children,
}: PropsWithChildren<{ reorder: Reorder; id: string; index: number; enabled: boolean }>) {
  const lifted = reorder.lifted === id;
  const setAbove = use(Above);
  useEffect(() => setAbove(lifted), [lifted, setAbove]);
  const gesture = usePanGesture({
    enabled,
    activateAfterLongPress: HOLD_MS,
    disableReanimated: true,
    onActivate: ({ absoluteY }) => reorder.lift(id, absoluteY),
    onUpdate: ({ absoluteY }) => reorder.moveTo(absoluteY),
    onDeactivate: ({ canceled }) => reorder.drop(canceled),
  });
  return (
    <GestureDetector gesture={gesture}>
      <View collapsable={false} onLayout={({ nativeEvent }) => reorder.measured(id, nativeEvent.layout.height)}>
        <Shifted drag={reorder.drag} index={index} order={reorder.order} lifted={lifted}>
          {children}
        </Shifted>
      </View>
    </GestureDetector>
  );
}

/** How far a row stands from its place. */
function offsetOf(drag: Drag | null, index: number, order: string): number {
  // In another order than the drag began in, the indexes mean other rows.
  if (!drag || drag.order !== order) return 0;
  const { from, to, dy, height } = drag;
  if (index === from) return dy;
  return index > from && index <= to ? -height : index < from && index >= to ? height : 0;
}

/** Follows the finger, or makes room for the row that does. */
function Shifted({
  drag,
  index,
  order,
  lifted,
  children,
}: PropsWithChildren<{ drag: Reorder['drag']; index: number; order: string; lifted: boolean }>) {
  const theme = useTheme();
  const still = useReducedMotion();
  const by = useSyncExternalStore(drag.subscribe, () => offsetOf(drag.get(), index, order));
  // Only the rows that make room glide. At the end all stand where they are at once.
  const glides = useSyncExternalStore(drag.subscribe, () => drag.get() !== null) && !lifted && !still;
  return (
    <Animated.View
      style={[
        lifted && [styles.lifted, { backgroundColor: theme.raised }],
        { transform: [{ translateY: by }] },
        glides && { transitionProperty: 'transform', transitionDuration: MS.change, transitionTimingFunction: 'ease-out' },
      ]}
    >
      {children}
    </Animated.View>
  );
}

const styles = StyleSheet.create({
  above: { elevation: 1 },
  lifted: { borderRadius: 18 },
});
