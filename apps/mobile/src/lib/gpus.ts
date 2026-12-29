import type { Gpu } from '@pocketop/protocol';

/**
 * The place of the graphics card that the overview shows: the pinned one, also while it sleeps. When
 * none is pinned, or that one is not there, the first that is awake.
 */
export function shownGpu(gpus: Gpu[], pinned: string | null | undefined): number {
  const own = gpus.findIndex(({ name }) => name === pinned);
  return own >= 0 ? own : Math.max(0, gpus.findIndex(({ asleep }) => !asleep));
}

/** `RTX 3050` for `NVIDIA GeForce RTX 3050 Laptop GPU`. A name without a model stays: `AMD GPU 2`. */
export function gpuName(name: string): string {
  const short = name
    .replace(/\((?:R|TM)\)|\b(?:NVIDIA|GeForce|AMD|Radeon|Intel|Laptop GPU|Generation)\b/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  return /[a-z].*\d{3}/i.test(short) ? short : name;
}
