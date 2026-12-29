// Where the lines before a row of a tree of processes stand, in points from its left edge. Without
// React Native, so that a test can tell what is joined to what.
import { treeLines, type TreeEntry } from '@pocketop/client/used.ts';

/** For each level that has lines: where its words begin, where its line stands, where its turn ends. */
const TEXT = [68, 96, 124, 152];
const LINE = [36, 76, 104, 132];
const END = [54, 83, 111, 139];
/** What is deeper stands a half step further in, without a line of its own. */
const DEEP = 168;
const WIDTH = 1.5;

export const textLeft = (level: number): number => TEXT[level - 1] ?? DEEP;

type Box = {
  key: string;
  style: {
    position: 'absolute';
    left: number;
    width: number;
    top: 0;
    bottom: 0 | '50%';
    marginBottom?: number;
    borderColor: string;
    borderLeftWidth: number;
    borderBottomWidth?: number;
    borderBottomLeftRadius?: number;
  };
};

/**
 * The views that draw the lines, as high as the row is. `headless` when nothing stands above the
 * first level.
 */
export function treeBoxes(row: Omit<TreeEntry, 'process'>, color: string, headless = false): Box[] {
  return treeLines(row, TEXT.length)
    .filter(({ column }) => !(headless && column === 1))
    .flatMap(({ column, own, on }) => {
      const left = LINE[column - 1]! - WIDTH / 2;
      // Both kinds are borders, so that a line is drawn as thick as the turn that it runs into.
      const line = { position: 'absolute', left, top: 0, borderColor: color, borderLeftWidth: WIDTH } as const;
      const boxes: Box[] = [];
      if (on) boxes.push({ key: `on ${column}`, style: { ...line, width: WIDTH, bottom: 0 } });
      // The turn to the row, in its middle.
      if (own) {
        boxes.push({
          key: `own ${column}`,
          style: {
            ...line,
            width: END[column - 1]! - left,
            bottom: '50%',
            marginBottom: -WIDTH / 2,
            borderBottomWidth: WIDTH,
            borderBottomLeftRadius: 8,
          },
        });
      }
      return boxes;
    });
}
