import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { Alert, ScrollView, ToastAndroid } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { bytes, moment, percentage, rate } from '@/lib/format';
import { useMachineState } from '@/machines';
import { Button, Card, Fact, Notice, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, MachineRoute, PermitNote, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';

const NEEDS = { processes: true };

export default function Route() {
  return (
    <MachineRoute>
      <ProcessDetails />
    </MachineRoute>
  );
}

function ProcessDetails() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const params = useLocalSearchParams<{ pid: string; started: string }>();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const now = useNow();
  const [busy, setBusy] = useState(false);

  const { processes } = state.live;
  // The start time tells it from a later process with the same number.
  const same = (pid: number, started: number) => pid === Number(params.pid) && started === Number(params.started);
  const process = processes.find(({ pid, started }) => same(pid, started));
  const online = state.status === 'online';

  if (!process) {
    if (processes.length === 0 || !online) return <ConnectionNote state={state} empty />;
    return (
      <Notice icon="check_circle" title="This process has ended">
        <Button label="Back" onPress={() => router.back()} />
      </Notice>
    );
  }

  const { pid, started, name } = process;
  const parent = processes.find((other) => other.pid === process.parent);

  const end = async () => {
    setBusy(true);
    try {
      await connection.act({ type: 'kill', pid, started });
      ToastAndroid.show(`${name} was ended`, ToastAndroid.SHORT);
    } catch (error) {
      Alert.alert(`${name} was not ended`, error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };
  const ask = () =>
    Alert.alert(`End ${name}?`, `Process ${pid} on ${machine.name}. What it has not saved is lost.`, [
      { text: 'Cancel', style: 'cancel' },
      { text: 'End process', style: 'destructive', onPress: end },
    ]);

  return (
    <ScrollView contentContainerStyle={[shared.content, { paddingBottom: insets.bottom + 16 }]}>
      {online ? null : <ConnectionNote state={state} empty={false} />}
      <Text size="headline" accessibilityRole="header" numberOfLines={2}>
        {name}
      </Text>
      <Card>
        <Fact name="CPU, of one core" value={percentage(process.cpu)} />
        <Fact name="Memory" value={bytes(process.memory)} />
        <Fact name="Disk" value={`${rate(process.readRate)} read · ${rate(process.writeRate)} write`} />
        <Fact
          name="Network"
          value={
            process.downRate === null && process.upRate === null
              ? 'Not measured on this machine'
              : `${rate(process.downRate ?? 0)} down · ${rate(process.upRate ?? 0)} up`
          }
        />
      </Card>
      <Card>
        <Fact name="Process ID" value={String(pid)} />
        <Fact name="User" value={process.user} />
        {process.service ? <Fact name="Service" value={process.service} /> : null}
        {process.container ? <Fact name="Container" value={process.container} /> : null}
        {parent ? <Fact name="Started by" value={`${parent.name} (${parent.pid})`} /> : null}
        <Fact name="Running since" value={moment(started * 1000, now)} />
      </Card>
      <Card title="Command">
        <Text size="small" selectable>
          {process.command}
        </Text>
      </Card>
      {!online ? null : state.permissions.kill ? (
        <Button kind="danger" label="End process" busy={busy} onPress={ask} />
      ) : (
        <PermitNote missing="kill" state={state} />
      )}
    </ScrollView>
  );
}
