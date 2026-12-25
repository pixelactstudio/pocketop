// The arithmetic of the graphs. No React, so that Node tests it directly. The functions marked
// 'worklet' also run on the UI thread, while a finger moves.

export type Point = { time: number; value: number };

/** Several values of one moment: lines beside each other, or parts of a whole. */
export type Sample = { time: number; values: readonly (number | null)[] };

/** The usual time between two points, so that a longer one reads as a gap. */
export function usualStep(times: readonly number[]): number {
  const steps = times.slice(1).map((time, index) => time - times[index]!);
  return steps.sort((a, b) => a - b)[Math.floor(steps.length / 2)] ?? 0;
}

/** Splits where time jumps or a value is missing. Nothing is drawn across a gap. */
export function runs(times: readonly number[], ys: readonly (number | null)[], longest: number): number[][] {
  const result: number[][] = [];
  let open = false;
  times.forEach((time, index) => {
    if (ys[index] === null || ys[index] === undefined) return void (open = false);
    if (!open || time - times[index - 1]! > longest) result.push([]);
    result.at(-1)!.push(index);
    open = true;
  });
  return result;
}

const round = (value: number) => Math.round(value * 10) / 10;

/** Whether the line through these points goes through the box, such as that of a word of the scale. */
export function passes(
  xs: readonly number[],
  ys: readonly (number | null)[],
  [left, right]: readonly [number, number],
  [top, bottom]: readonly [number, number],
): boolean {
  return xs.some((x, i) => {
    const [from, y, to] = [ys[i - 1], ys[i], xs[i - 1]];
    if (to === undefined || from === null || from === undefined || y === null || y === undefined) return false;
    return x >= left && to <= right && Math.max(from, y) >= top && Math.min(from, y) <= bottom;
  });
}

/** The line through the values, and the area between it and the height `foot`. */
export function paths(
  times: readonly number[],
  xs: readonly number[],
  ys: readonly (number | null)[],
  foot: number,
  longest = usualStep(times) * 2.5,
): { line: string; area: string } {
  let line = '';
  let area = '';
  for (const run of runs(times, ys, longest)) {
    const along = run.map((i) => `${round(xs[i]!)} ${round(ys[i]!)}`).join('L');
    const [first, last] = [round(xs[run[0]!]!), round(xs[run.at(-1)!]!)];
    // A single point has no length. A round line cap makes it a dot.
    line += `M${along}${run.length === 1 ? 'h0' : ''}`;
    area += `M${first} ${foot}L${along}L${last} ${foot}Z`;
  }
  return { line, area };
}

/**
 * The tops of the layers of a whole whose parts are given the largest first, the rest last. The
 * first top is the sum of all, and the last one is the rest alone, at the foot.
 */
export function stack(parts: readonly (readonly (number | null)[])[]): (number | null)[][] {
  const tops: (number | null)[][] = [];
  for (let layer = parts.length - 1; layer >= 0; layer--) {
    const below = tops[0];
    tops.unshift(
      parts[layer]!.map((value, i) => {
        if (value === null || (below && below[i] === null)) return null;
        return value + (below ? below[i]! : 0);
      }),
    );
  }
  return tops;
}

/** The index of the value closest to `wanted` in a sorted list. */
export function nearest(sorted: readonly number[], wanted: number): number {
  'worklet';
  let low = 0;
  let high = sorted.length - 1;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (sorted[middle]! < wanted) low = middle + 1;
    else high = middle;
  }
  return low > 0 && wanted - sorted[low - 1]! <= sorted[low]! - wanted ? low - 1 : low;
}

/**
 * The parts of a curve on the far side of a limit: the areas between the line of the limit and the
 * curve, and where each of them begins and ends. Heights are those on the screen, so above means a
 * smaller y.
 */
export function over(
  xs: readonly number[],
  ys: readonly number[],
  limit: number,
  below: boolean,
): { area: string; spans: [number, number][] } {
  'worklet';
  const past = (y: number) => (below ? y > limit : y < limit);
  let area = '';
  const spans: [number, number][] = [];
  let start = -1;
  let shape = '';
  for (let i = 0; i < xs.length; i++) {
    const x = xs[i]!;
    const y = ys[i]!;
    const is = past(y);
    const was = i > 0 && past(ys[i - 1]!);
    // Where the curve crosses the limit between two points.
    const cross = i > 0 && is !== was ? xs[i - 1]! + ((limit - ys[i - 1]!) / (y - ys[i - 1]!)) * (x - xs[i - 1]!) : x;
    if (is && !was) {
      start = cross;
      shape = `M${cross} ${limit}`;
    }
    if (is) shape += `L${x} ${y}`;
    const ends = is ? i === xs.length - 1 : was;
    if (ends) {
      const end = is ? x : cross;
      area += `${shape}L${end} ${limit}Z`;
      spans.push([start, end]);
    }
  }
  return { area, spans };
}

/**
 * Calls `draw` with 1 to `steps`, evenly over `ms`. With timers, because an animation of Reanimated
 * works with every frame of the screen, also with those in which nothing moves. Each time is counted
 * from the start, so that a late step does not delay the ones after it. Returns what ends it.
 */
export function inSteps(steps: number, ms: number, draw: (step: number) => void): () => void {
  const start = performance.now();
  let timer: ReturnType<typeof setTimeout>;
  const wait = (step: number) => {
    timer = setTimeout(
      () => {
        draw(step);
        if (step < steps) wait(step + 1);
      },
      Math.max(0, start + (step * ms) / steps - performance.now()),
    );
  };
  wait(1);
  return () => clearTimeout(timer);
}
