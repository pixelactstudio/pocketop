// Open ports: what listens, who can reach it, and what opened since yesterday.
import { useState } from 'react';
import { View } from 'react-native';
import { byProgram, groupPorts, isFresh, PLACES, type OpenPort, type Place } from '@pocketop/client/addresses.ts';
import { clean } from '@pocketop/client/check.ts';
import { midnight, when } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';

import { Chips } from '@/ui/button';
import { Stage } from '@/ui/fold';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { PlaceTitle, PortRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Headline } from '@/ui/stage';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { Waiting } from '@/ui/waiting';

/** The processes say which service or container a port belongs to. */
const NEEDS = { ports: true, processes: true };
const MONTH = 30 * 86_400_000;

export default function Ports() {
  const { machine, connection } = useEntry();
  const open = useOpenPage();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  const now = useNow();
  const [chosen, setChosen] = useState<string>('All');
  // The same array while no port opens or closes, so the page stands still.
  const ports = usePick(connection, ({ live }) => live.ports);
  // In whole minutes, as both values move with each second.
  const booted = usePick(connection, ({ live }) => Math.round((live.time / 1000 - live.uptimeSecs) / 60) * 60_000);
  // Says when a port was opened.
  const { data: events } = useAnswer(`port events ${Math.floor(now / 300_000)}`, frame.status === 'online', () =>
    connection.events({ from: Date.now() - MONTH, to: Date.now() + 60_000 }, 500, ['port']),
  );
  const groups = groupPorts(ports, events ?? []);
  const all = groups.flatMap((group) => group.ports);
  const isNew = (port: OpenPort) => isFresh(port, midnight(now, -1), booted);
  const fresh = all.filter(isNew).length;
  const reached = sum(groups, ({ place, ports }) => (place === 'machine' ? 0 : ports.length));
  const chipOf = (place: Place) => (place === 'machine' ? `Only ${machine.name}` : place === 'private' ? 'Local' : PLACES[place]);
  const chips = ['All', ...groups.map(({ place }) => chipOf(place))];
  // A group can go while it is chosen.
  const shown = chips.includes(chosen) ? chosen : 'All';

  // Read when the ports change, not each second: the page stands still.
  const runsIn = new Map(connection.state.live.processes.map((one) => [one.pid, one.container ?? one.service]));
  const ownerOf = ({ pid }: OpenPort) => (pid === null ? null : runsIn.get(pid));

  const openOwner = ({ pid, process }: OpenPort) => {
    const found = connection.state.live.processes.find((one) => one.pid === pid);
    if (!found) return open('app', { name: process! });
    if (found.container !== null) return open('container', { name: found.container });
    if (found.service !== null) return open('service', { name: found.service });
    return open('process', { pid: String(found.pid), started: String(found.started), name: found.name });
  };

  return (
    <MachinePage title="Open ports" state={frame} live>
      {ports.length === 0 ? (
        <Waiting state={frame} />
      ) : (
        <>
          <Stage>
            <Headline
              value={String(all.length)}
              unit="open"
              below={`${reached || 'None'} can be reached from other devices${fresh ? `, ${fresh} new` : ''}`}
              old={frame.status !== 'online'}
            />
            {groups.length > 1 ? (
              <Chips
                label="Who can reach them"
                options={chips}
                counts={{ All: all.length, ...Object.fromEntries(groups.map((group) => [chipOf(group.place), group.ports.length])) }}
                value={shown}
                onChange={setChosen}
                top={8}
              />
            ) : null}
          </Stage>
          <Sheet>
            {groups
              .filter(({ place }) => shown === 'All' || chipOf(place) === shown)
              .map((group) => (
                <View key={group.place}>
                  <PlaceTitle
                    title={group.place === 'machine' ? `Only ${machine.name}` : PLACES[group.place]}
                    count={group.ports.length}
                    addresses={group.addresses.map(clean)}
                  />
                  {byProgram(group.ports, ownerOf).map(({ ports, protocols, numbers }) => {
                    const [first] = ports as [OpenPort];
                    const one = ports.length === 1;
                    const opened = isNew(first) ? `Opened ${when(first.opened!, now)}` : undefined;
                    return (
                      <PortRow
                        key={`${first.protocol} ${first.port} ${first.process} ${ownerOf(first)}`}
                        name={first.process ?? '?'}
                        inside={ownerOf(first)}
                        title={first.process === null ? 'Unknown program' : clean(first.process)}
                        second={one ? opened : numbers}
                        value={one ? String(first.port) : `${ports.length} ports`}
                        protocol={protocols}
                        isNew={ports.some(isNew)}
                        onPress={first.process === null ? undefined : () => openOwner(first)}
                      />
                    );
                  })}
                </View>
              ))}
          </Sheet>
        </>
      )}
    </MachinePage>
  );
}
