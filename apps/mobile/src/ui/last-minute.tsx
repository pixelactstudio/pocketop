// The live graph of a page: the last minute, grey with clock times after a lost connection.
import { use, useRef, type ComponentProps } from 'react';
import { Pressable } from 'react-native';
import type { State } from '@pocketop/client/connection.ts';
import { clockExactly } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';

import phone from '../../modules/pocketop-phone/index.ts';
import { hold } from '../held.ts';
import { LiveGraph } from './graphs/live.tsx';
import { useEntry } from './machine.tsx';
import { Grows } from './panes.ts';

export function LastMinute({
  state,
  what,
  format,
  onPress,
  ...graph
}: Omit<ComponentProps<typeof LiveGraph>, 'old' | 'times' | 'label'> & {
  state: State;
  /** For TalkBack, such as "CPU". */
  what: string;
  /** A value of the first line in words. */
  format: (value: number) => string;
  /** A second way to what the headline opens. */
  onPress?: () => void;
}) {
  const { connection } = useEntry();
  const grows = use(Grows) !== null;
  const letGo = useRef<(() => void) | null>(null);
  const old = state.status !== 'online';
  const last = state.live.time;
  const values = graph.samples.flatMap(({ values }) => (values[0] === null || graph.layers ? [] : [values[0]!]));
  const label = values.length
    ? `${what} over the last minute, between ${format(Math.min(...values))} and ${format(Math.max(...values))}`
    : `${what} over the last minute`;
  const drawn = (
    <LiveGraph
      {...graph}
      old={old}
      times={old ? [clockExactly(last - 60_000), clockExactly(last - 30_000), clockExactly(last)] : undefined}
      label={label}
      read={({ time, values }) => {
        const known = values.filter((value) => value !== null);
        // Of parts, their sum, and of two lines both.
        return [clockExactly(time), graph.layers ? format(sum(known, (value) => value)) : known.map(format).join(', ')];
      }}
      onHold={(holds) => {
        letGo.current?.();
        letGo.current = holds ? hold(connection) : null;
        if (holds) phone.tick().catch(console.warn);
      }}
    />
  );
  if (!onPress) return drawn;
  return (
    <Pressable accessible={false} onPress={onPress} style={grows && { flexGrow: 1 }}>
      {drawn}
    </Pressable>
  );
}
