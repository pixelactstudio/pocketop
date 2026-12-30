// One network interface: what it receives and sends now, its addresses, and what was recorded.
import { useLocalSearchParams } from 'expo-router';
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { speed, speedParts } from '@pocketop/client/format.ts';
import { samplesOf } from '@pocketop/client/measures.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { copy } from '@/copy';
import { useMachineState } from '@/machines';
import { LastMinute } from '@/ui/last-minute';
import { useEntry } from '@/ui/machine';
import { MachinePage, useSay } from '@/ui/page';
import { RecordedTraffic } from '@/ui/recorded-traffic';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline } from '@/ui/stage';
import { useFrame, useWatch } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { networks: true };

export default function Interface() {
  const { name = '' } = useLocalSearchParams<{ name?: string }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title={clean(name)} state={frame} live>
      {frame.live.time === 0 ? <Waiting state={frame} /> : <Now name={name} />}
    </MachinePage>
  );
}

function Now({ name }: { name: string }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const say = useSay();
  const own = state.live.networks.find((one) => one.name === name);
  if (!own) {
    return (
      <>
        <Says text="This interface is not there now." />
        <Sheet>
          <RecordedTraffic name={name} />
        </Sheet>
      </>
    );
  }
  const down = speedParts(own.downRate);
  const samples = samplesOf(state.recent, 'networks', (live) => {
    const found = live.networks.find((one) => one.name === name);
    return found ? [found.downRate, found.upRate] : null;
  });
  const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values.map(Number))), 1024);
  const addresses = own.addresses ?? [];
  return (
    <>
      <Groups>
        <View>
          <Headline
            value={down.number}
            unit={`${down.unit} down`}
            below={`${speed(own.upRate)} up`}
            keys
            old={state.status !== 'online'}
          />
          <LastMinute state={state} what="Download" format={speed} samples={samples} top={top} scale={{ upper: speed(top) }} />
        </View>
      </Groups>
      <Sheet>
        {addresses.length > 0 ? (
          <View>
            <SectionTitle title="Addresses" note="Hold one to copy it" />
            {addresses.map((address) => (
              <FactRow
                key={address}
                name={address.includes(':') ? 'IPv6' : 'IPv4'}
                value={clean(address)}
                onLongPress={() => {
                  copy(clean(address)).then(() => say({ text: 'Copied' }));
                }}
              />
            ))}
          </View>
        ) : null}
        {own.physical ? (
          <RecordedTraffic name={name} />
        ) : (
          <Says text="This interface is virtual. Only physical ones are recorded." />
        )}
      </Sheet>
    </>
  );
}
