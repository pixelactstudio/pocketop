// Open ports: what listens, who can reach it, and what opened since yesterday.
import { View } from 'react-native';

import { groupPorts, PLACES, type OpenPort, type Place } from '@/lib/addresses';
import { clean } from '@/lib/check';
import { midnight, when } from '@/lib/format';
import { sum } from '@/lib/live';
import { Stage } from '@/ui/fold';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { PortRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Headline, SmallFigure } from '@/ui/stage';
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
  // The same array while no port opens or closes, so the page stands still.
  const ports = usePick(connection, ({ live }) => live.ports);
  // Says when a port was opened.
  const { data: events } = useAnswer(`port events ${Math.floor(now / 300_000)}`, frame.status === 'online', () =>
    connection.events({ from: Date.now() - MONTH, to: Date.now() + 60_000 }, 500, ['port']),
  );
  const groups = groupPorts(ports, events ?? []);
  const all = groups.flatMap((group) => group.ports);
  const isNew = ({ opened }: OpenPort) => opened !== null && opened >= midnight(now, -1);
  const fresh = all.filter(isNew).length;
  const placeName = (place: Place) => (place === 'machine' ? `Only ${machine.name}` : PLACES[place]);

  // Read when the ports change, not each second: the page stands still.
  const runsIn = new Map(connection.state.live.processes.map((one) => [one.pid, one.container ?? one.service]));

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
              below={fresh ? `${fresh} new since yesterday` : 'Nothing new since yesterday'}
              old={frame.status !== 'online'}
            >
              {groups.map((group) => (
                <SmallFigure
                  key={group.place}
                  value={String(sum(groups, (one) => (one === group ? one.ports.length : 0)))}
                  label={group.place === 'all' ? 'all networks' : group.place === 'machine' ? `only ${machine.name}` : PLACES[group.place]}
                />
              ))}
            </Headline>
          </Stage>
          <Sheet>
            {groups.map((group) => (
              <View key={group.place}>
                <SectionTitle title={placeName(group.place)} note={clean(group.addresses.join(', '))} />
                {group.ports.map((port) => (
                  <PortRow
                    key={`${port.protocol} ${port.port} ${port.process} ${port.address}`}
                    name={port.process ?? '?'}
                    inside={port.pid === null ? undefined : runsIn.get(port.pid)}
                    title={port.process === null ? 'Unknown program' : clean(port.process)}
                    second={isNew(port) ? `Opened ${when(port.opened!, now)}` : undefined}
                    port={port.port}
                    protocol={port.protocol}
                    isNew={isNew(port)}
                    onPress={port.process === null ? undefined : () => openOwner(port)}
                  />
                ))}
              </View>
            ))}
          </Sheet>
        </>
      )}
    </MachinePage>
  );
}
