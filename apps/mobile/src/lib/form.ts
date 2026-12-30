// How the app arranges itself: one page as on a phone, or two on an unfolded phone or a tablet. It
// only depends on the room of the window and on the fold in it, never on the model of a device.

/** A fold or hinge as Android tells of it, in dp of the window. */
export type Fold = {
  left: number;
  top: number;
  right: number;
  bottom: number;
  vertical: boolean;
  /** Folded half way, not flat. */
  half: boolean;
};

/**
 * `open` and `wide` have two pages beside each other, `wide` with the tabs at the left. `table` is a
 * phone that stands half folded, with one above the other.
 */
export type Form = 'phone' | 'open' | 'wide' | 'table';

/** Where the first page ends and the second begins: from the left, or from the top with `table`. */
export type Arrangement = { form: Form; from: number; to: number };

/** Two pages need this on the smaller side of the window. */
const TWO_PAGES = 600;
/** From this width the window is low, so the tabs go to the left. */
const RAIL = 840;
/** No page gets smaller than this, also where the fold is near an edge of the window. */
const LEAST = 240;

/** A cover screen is nearly as wide as it is high: a phone, with less room for graphs below each other. */
export const isShortCover = (width: number, height: number) =>
  width >= 440 && width < TWO_PAGES && height > width && height < 1.7 * width;

export function formOf(width: number, height: number, fold: Fold | null): Arrangement {
  if (Math.min(width, height) < TWO_PAGES) return { form: 'phone', from: 0, to: 0 };
  const table = fold !== null && !fold.vertical && fold.half;
  const form: Form = table ? 'table' : width >= RAIL ? 'wide' : 'open';
  const size = table ? height : width;
  const middle = { form, from: size / 2, to: size / 2 };
  // The real fold counts when it runs the way the pages are divided.
  if (!fold || fold.vertical === table) return middle;
  const [from, to] = table ? [fold.top, fold.bottom] : [fold.left, fold.right];
  return from < LEAST || size - to < LEAST ? middle : { form, from, to };
}
