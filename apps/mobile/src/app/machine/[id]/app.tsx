import { Stack, useLocalSearchParams } from 'expo-router';
import { FlatList, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { bytes, moment } from '@/lib/format';
import { useMachineState } from '@/machines';
import { Bar, Notice, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, MachineRoute, useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';

export default function Route() {
  return (
    <MachineRoute>
      <Addresses />
    </MachineRoute>
  );
}

/** Which addresses an app talked to, in the range that the history showed. */
function Addresses() {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const params = useLocalSearchParams<{ name: string; from: string; to: string }>();
  const insets = useSafeAreaInsets();
  const now = useNow();
  const { name } = params;
  const range = { from: Number(params.from), to: Number(params.to) };
  const online = state.status === 'online';

  const { data, error, loading } = useAnswer('addresses', online, () => connection.usage(range, name));
  const traffic = (address: { downBytes: number; upBytes: number }) => address.downBytes + address.upBytes;
  const addresses = (data ?? []).filter((address) => traffic(address) > 0).sort((a, b) => traffic(b) - traffic(a));
  const most = addresses[0] ? traffic(addresses[0]) : 1;

  return (
    <>
      <Stack.Screen options={{ title: name }} />
      <FlatList
        data={addresses}
        keyExtractor={(address) => address.name}
        contentContainerStyle={{ paddingBottom: insets.bottom + 16 }}
        ListHeaderComponent={
          <View style={shared.content}>
            {online ? null : <ConnectionNote state={state} empty={data === null} />}
            <Text color="muted">
              Addresses that {name} talked to, {moment(range.from, now)} to {moment(range.to, now)}
            </Text>
          </View>
        }
        renderItem={({ item }) => (
          <View accessible style={styles.address}>
            <Text selectable numberOfLines={1} ellipsizeMode="middle">
              {item.name}
            </Text>
            <Bar percent={(traffic(item) / most) * 100} />
            <Text size="small" color="muted">
              {bytes(item.downBytes)} down · {bytes(item.upBytes)} up
            </Text>
          </View>
        )}
        ListEmptyComponent={
          error ? (
            <Notice icon="error" title="The addresses did not arrive" text={error} />
          ) : data ? (
            <Notice
              title="No addresses were recorded"
              text="The app did not use the network in this time, or the machine does not measure network use per process. The overview says so then."
            />
          ) : loading ? (
            <Notice busy title="Reading the addresses…" />
          ) : undefined
        }
      />
    </>
  );
}

const styles = StyleSheet.create({
  address: { paddingHorizontal: 16, paddingVertical: 8, gap: 6 },
});
