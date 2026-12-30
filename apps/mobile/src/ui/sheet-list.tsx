// A long list on the sheet, with what stands above it on the stage. Only what is seen is drawn, and
// its order can be held still while a finger is on it.
import { use, useEffect, useRef, useState, type ReactElement, type ReactNode } from 'react';
import {
  FlatList,
  KeyboardAvoidingView,
  StyleSheet,
  View,
  type FlatListProps,
  type ListRenderItem,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Beside } from './choosing.ts';
import { Covered, Rail } from './panes.ts';
import { Pull } from './pull.tsx';
import { radius, space, useTheme } from './theme.ts';

/** Long enough for a second tap before the rows move again. */
const RELEASE_MS = 600;

/**
 * The items as they were ordered when the finger came down. `merge` puts the items of now into that
 * order. `of` names the order that is wanted: another one lets go at once.
 */
export function useHeld<T>(items: T, of: string, merge: (now: T, held: T) => T) {
  const [held, setHeld] = useState<{ of: string; items: T } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const scrolling = useRef(false);
  useEffect(() => () => clearTimeout(timer.current), []);

  const shown = held?.of === of ? merge(items, held.items) : items;
  const hold = () => {
    clearTimeout(timer.current);
    setHeld((before) => (before?.of === of ? before : { of, items: shown }));
  };
  const release = () => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setHeld(null), RELEASE_MS);
  };
  const scroll = () => {
    scrolling.current = true;
    hold();
  };
  const rest = () => {
    scrolling.current = false;
    release();
  };
  return {
    shown,
    /** For the list. */
    touch: {
      onTouchStart: hold,
      // While the list scrolls, its own events say when it rests.
      onTouchEnd: () => (scrolling.current ? undefined : release()),
      onTouchCancel: () => (scrolling.current ? undefined : release()),
      onScrollBeginDrag: scroll,
      onScrollEndDrag: rest,
      onMomentumScrollBegin: scroll,
      onMomentumScrollEnd: rest,
    },
  };
}

export function SheetList<T>({
  above,
  tabs = false,
  renderItem,
  empty,
  ...list
}: Omit<FlatListProps<T>, 'renderItem' | 'ListHeaderComponent' | 'ListFooterComponent' | 'ListEmptyComponent'> & {
  /** On the stage, it scrolls away with the list. */
  above?: ReactNode;
  /** Leaves room for the tabs that lie over it. */
  tabs?: boolean;
  renderItem: ListRenderItem<T>;
  /** On the sheet, when there is nothing to list. */
  empty?: ReactElement;
}) {
  const theme = useTheme();
  const { bottom } = useSafeAreaInsets();
  const rail = use(Rail);
  const covered = use(Covered);
  // As in `Sheet`.
  const under = (use(Beside) !== null && covered > 0) || (tabs && !rail);
  const ground = { backgroundColor: theme.sheet };
  return (
    // The list ends above the keyboard, so its last rows can be reached.
    <KeyboardAvoidingView behavior="padding" style={styles.screen}>
      <FlatList
        refreshControl={use(Pull)}
        {...list}
        keyboardShouldPersistTaps="handled"
        initialNumToRender={14}
        maxToRenderPerBatch={14}
        windowSize={7}
        contentContainerStyle={styles.grow}
        ListHeaderComponent={
          <>
            {above}
            <View style={[styles.top, ground]} />
          </>
        }
        ListEmptyComponent={empty ? <View style={ground}>{empty}</View> : undefined}
        ListFooterComponentStyle={styles.grow}
        ListFooterComponent={
          <View style={[styles.fill, ground, { minHeight: under ? 88 + bottom : Math.max(space.stage, bottom) }]} />
        }
        renderItem={(item) => <View style={ground}>{renderItem(item)}</View>}
      />
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  grow: { flexGrow: 1 },
  fill: { flexGrow: 1 },
  top: { height: 12, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
});
