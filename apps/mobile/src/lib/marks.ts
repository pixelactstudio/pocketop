// The mark of a program, service or container as one path, for widgets: Android draws them without
// this app, and does not know its tables.
import { markOf, SIGN_OF, type Fallback, type Kind } from '@pocketop/client/kinds.ts';

import { ICONS } from '../ui/icons.ts';
import { logoPath } from '../ui/logos.ts';

export type WidgetMark = {
  /** On a grid of 24 by 24. */
  path: string;
  /** A logo is filled. A sign is lines, 2 wide with round ends. */
  filled: boolean;
};

const made = new Map<string, WidgetMark | null>();

export function widgetMark(name: string, inside: string | null, kind: Fallback): WidgetMark | null {
  let token = markOf(name, inside, kind);
  // Its own logo is several paths on another grid.
  if (token === 'pocketop') token = `.${kind}`;
  let mark = made.get(token);
  if (mark === undefined) {
    const isSign = token.startsWith('.');
    const path = plainPath(isSign ? ICONS[SIGN_OF[token.slice(1) as Kind]] : (logoPath(token) ?? ''));
    made.set(token, (mark = path ? { path, filled: !isSign } : null));
  }
  return mark;
}

/** How many numbers each command takes. */
const TAKES: Record<string, number> = { m: 2, l: 2, h: 1, v: 1, c: 6, s: 4, q: 4, t: 2, a: 7, z: 0 };
const NUMBER = /[\s,]*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)/iy;
const FLAG = /[\s,]*([01])/y;
const COMMAND = /[\s,]*([mlhvcsqtaz])/iy;
const END = /[\s,]*$/y;

/**
 * The same path with a space between all numbers. The two flags of an arc may stand together with the
 * number behind them, such as `0 012.6`, which Android would read as one number. Null for what is no path.
 */
export function plainPath(path: string): string | null {
  let at = 0;
  const next = (what: RegExp): string | null => {
    what.lastIndex = at;
    const found = what.exec(path);
    if (found) at = what.lastIndex;
    return found && (found[1] ?? '');
  };
  const words: string[] = [];
  while (next(END) === null) {
    const command = next(COMMAND);
    if (command === null) return null;
    words.push(command);
    const takes = TAKES[command.toLowerCase()]!;
    for (let count = 0; takes > 0; count++) {
      const place = count % takes;
      const isFlag = takes === 7 && (place === 3 || place === 4);
      const number = next(isFlag ? FLAG : NUMBER);
      if (number === null) {
        if (count === 0 || place !== 0) return null;
        break;
      }
      words.push(number);
    }
  }
  return words.length > 0 ? words.join(' ') : null;
}
