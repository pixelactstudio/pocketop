// The processes of a service or a container, and what they say together.
import { View } from 'react-native';
import type { Port, Process } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { cores, size } from '@pocketop/client/format.ts';
import { byUse, type Measure } from '@pocketop/client/programs.ts';
import { portsText } from '@pocketop/client/used.ts';

import { useMachineState } from '../machines.ts';
import { useEntry } from './machine.tsx';
import { useOpenPage } from './program-rows.tsx';
import { ProcessRow, SectionTitle } from './rows.tsx';
import { usePick } from './use-live.ts';

/** The three that use the most, and the way to all of them. */
export function Members({ of, measure }: { of: (process: Process) => boolean; measure: Measure }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const open = useOpenPage();
  const all = byUse(state.live.processes.filter(of), measure);
  const first = all[0];
  if (!first) return null;
  const openIt = (page: 'process' | 'family', { pid, started, name }: Process) =>
    open(page, { pid: String(pid), started: String(started), name });
  return (
    <View>
      <SectionTitle
        title="Processes"
        link={all.length > 1 ? { label: `All ${all.length}, as a tree`, onPress: () => openIt('family', first) } : undefined}
      />
      {all.slice(0, 3).map((process) => (
        <ProcessRow
          key={process.pid}
          name={process.name}
          inside={process.container ?? process.service}
          title={clean(process.name)}
          second={`Process ${process.pid}`}
          value={cores(process.cpu)}
          other={size(process.memory)}
          state={state.status === 'online' ? undefined : 'old'}
          onPress={() => openIt('process', process)}
        />
      ))}
    </View>
  );
}

/** Who can reach what these processes listen on, as words. */
export function useMemberPorts(of: (process: Process) => boolean): string {
  const { machine, connection } = useEntry();
  return usePick(connection, ({ live }) => {
    const pids = new Set(live.processes.filter(of).map(({ pid }) => pid));
    return portsText(live.ports.filter((port: Port) => port.pid !== null && pids.has(port.pid)), machine.name);
  });
}
