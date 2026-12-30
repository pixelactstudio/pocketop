// A list with the page of the chosen row beside it: what the list and the page know of each other.
// `list-page.tsx` arranges the two.
import { useLocalSearchParams, useRouter } from 'expo-router';
import { createContext, use, useEffect } from 'react';

export type Chosen = { page: string; params: Record<string, string> };

/** For a list with room for a page beside it: a tap puts the page there. Null where it opens as usual. */
export const Choosing = createContext<{
  chosen: Chosen | null;
  choose: (chosen: Chosen) => void;
  /** The choices that stood in their list once. One of them that is not there now is gone. */
  seen: Set<string>;
} | null>(null);

/** For a page that stands beside its list. Null where a page has the screen to itself. */
export const Beside = createContext<{
  params: Record<string, string>;
  /** In place of going back, when the page is done. With a choice, that one comes next. */
  done: (next?: Chosen) => void;
  /** What was typed and not saved, by what it is about. */
  drafts: Map<string, unknown>;
  /** A sheet is open over the page: it stays when the phone is folded. Call what comes back when it closes. */
  hold: () => () => void;
} | null>(null);

/** What a page is about: from beside its list, else from its route. */
export function useParams<T extends Record<string, string | undefined>>(): Partial<T> {
  const route = useLocalSearchParams();
  return (use(Beside)?.params ?? route) as Partial<T>;
}

/** For the top bar of a page that can stand beside its list, where there is nothing to go back to. */
export function useGoBack(): (() => void) | undefined {
  const router = useRouter();
  return use(Beside) ? undefined : () => router.back();
}

/** For the rows of a list. Undefined where none is ever chosen, as on a phone. */
export function useMarked(): (is: (chosen: Chosen) => boolean) => boolean | undefined {
  const choosing = use(Choosing);
  return (is) => (choosing ? choosing.chosen !== null && is(choosing.chosen) : undefined);
}

/** Chooses `first` while nothing is chosen, and again once the chosen one has left the list. */
export function useFirstChosen(first: Chosen | undefined, there: (chosen: Chosen) => boolean) {
  const choosing = use(Choosing);
  useEffect(() => {
    if (!choosing) return;
    const { chosen, choose, seen } = choosing;
    const key = JSON.stringify(chosen);
    if (chosen && there(chosen)) seen.add(key);
    // One that never stood in the list is new, such as a rule under its new name.
    else if (first && (!chosen || seen.has(key))) choose(first);
  });
}
