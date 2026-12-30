// The two pages of an unfolded phone or a tablet: how the window is arranged, what a page gives its
// stage and its sheet, and how much room something in one of them has.
import { createContext, use, useCallback, useState, useSyncExternalStore } from 'react';
import { useWindowDimensions, type LayoutChangeEvent } from 'react-native';

import phone from '../../modules/pocketop-phone/index.ts';
import { formOf } from '../lib/form.ts';

const listeners = new Set<() => void>();
phone.addListener('onFold', () => {
  fold = phone.fold();
  for (const listener of listeners) listener();
});
let fold = phone.fold();

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export function useForm() {
  const { width, height } = useWindowDimensions();
  const seen = useSyncExternalStore(subscribe, () => fold);
  return { ...formOf(width, height, seen), width, height };
}

export const RAIL = 72;
/** What the tabs at the left take from the first page. 0 where there are none. */
export const Rail = createContext(0);
/** What the tabs at the bottom cover. 0 where there are none. */
export const Covered = createContext(0);

/** The width of a pane, where something stands in one. */
export const PaneWidth = createContext<number | null>(null);
/** Use this to measure, not the window, which can hold two pages. */
export function useRoom(): number {
  const { width } = useWindowDimensions();
  return use(PaneWidth) ?? width;
}

/** In a stage of two pages: its graph takes the room that is left, and no less than this. */
export const Grows = createContext<number | null>(null);

/** How a page divides its stage and its sheet. */
export type Split =
  /** `left` is the width of the stage, `at` where the sheet begins, `right` how wide it is. */
  | { table: false; left: number; at: number; right: number }
  /** Above and below the fold: `upper` is the height of the stage, `hinge` what the fold hides. */
  | { table: true; upper: number; hinge: number; width: number };

type PagePanes = {
  /** Whether the page scrolls, and not a list of its own. */
  scrolls: boolean;
  /** Null for one page, as on a phone, and for a page without a stage. */
  split: Split | null;
  /** A stage says that it is there. Call what comes back when it is gone. */
  addStage: () => () => void;
};

export const Panes = createContext<PagePanes | null>(null);

/** For a page. `onTop` goes on what stays above the stage and the sheet. */
export function usePanes(scrolls: boolean) {
  const { form, from, to, width } = useForm();
  const rail = use(Rail);
  // A page that stands in a pane keeps to one column.
  const inPane = use(PaneWidth) !== null;
  const [stages, setStages] = useState(0);
  const [top, setTop] = useState(0);
  const addStage = useCallback(() => {
    setStages((count) => count + 1);
    return () => setStages((count) => count - 1);
  }, []);
  const split: Split | null =
    !scrolls || inPane || stages === 0 || form === 'phone'
      ? null
      : form === 'table'
        ? { table: true, upper: from - top, hinge: to - from, width }
        : { table: false, left: from - rail, at: to - rail, right: width - to };
  return {
    panes: { scrolls, split, addStage },
    onTop: ({ nativeEvent }: LayoutChangeEvent) => setTop(nativeEvent.layout.height),
  };
}
