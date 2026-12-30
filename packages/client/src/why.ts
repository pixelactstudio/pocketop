import type { Metric } from '@pocketop/protocol';

/** A finding in a few words, for one line: `processor 75% busy` out of `The processor was 75% busy`. */
export const shortly = (says: string): string =>
  says
    .replace(/^The (\w)/, (_, first: string) => first.toLowerCase())
    .replace(/^(Memory|Swap) /, (name) => name.toLowerCase())
    .replace(/ was at /, ' at ')
    .replace(/ (?:was|is) /, ' ');

const SIGNS = {
  cpu: 'processor',
  memory: 'memory',
  swap: 'memory',
  disk: 'disk',
  network: 'network',
  temperature: 'heat',
  gpu: 'graphics',
} as const;

/** The sign of what a finding is about. A newer agent can know more than this. */
export const signOf = ({ metric }: { metric: Metric }) =>
  SIGNS[metric.split('.')[0] as keyof typeof SIGNS] ?? 'info';
