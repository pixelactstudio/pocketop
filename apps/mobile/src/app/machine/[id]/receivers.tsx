import { useRouter } from 'expo-router';
import { FlatList, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { kindLabel } from '@/lib/receivers';
import { useMachineState } from '@/machines';
import { Button, Notice, Row, styles as shared } from '@/ui/kit';
import { ConnectionNote, MachineRoute, OldNote, PermitNote, useAnswer, useEntry } from '@/ui/machine';

export default function Route() {
  return (
    <MachineRoute>
      <Receivers />
    </MachineRoute>
  );
}

function Receivers() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection);
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const online = state.status === 'online';
  const key = state.old ? null : `receivers ${state.edits}`;
  const receivers = useAnswer(key, online, () => connection.receivers());
  if (state.old) return <OldNote />;

  const open = (name?: string) =>
    router.push({ pathname: '/machine/[id]/receiver', params: { id: machine.fingerprint, name } });
  return (
    <FlatList
      data={receivers.data ?? []}
      keyExtractor={({ name }) => name}
      renderItem={({ item }) => (
        <Row
          icon="send"
          title={item.name}
          text={`${kindLabel(item.kind)} · ${item.inFile ? 'In the config file' : 'Own receiver'}`}
          onPress={() => open(item.name)}
        />
      )}
      contentContainerStyle={{ paddingBottom: insets.bottom + 16 }}
      refreshing={receivers.loading && receivers.data !== null}
      onRefresh={receivers.reload}
      ListHeaderComponent={
        <View style={shared.content}>
          {online ? null : <ConnectionNote state={state} empty={receivers.data === null} />}
          {online && state.permissions.alerts ? (
            <Button kind="filled" icon="add" label="Add a receiver" onPress={() => open()} />
          ) : null}
          {receivers.data?.length && receivers.error ? (
            <Notice icon="error" title="The receivers are not up to date" text={receivers.error} />
          ) : null}
        </View>
      }
      ListEmptyComponent={
        receivers.error ? (
          <Notice icon="error" title="The receivers did not arrive" text={receivers.error} />
        ) : receivers.loading ? (
          <Notice busy title="Reading the receivers…" />
        ) : receivers.data ? (
          <Notice
            icon="notifications_off"
            title="Nobody gets a message"
            text="There is no receiver, so alerts are only shown in this app and on the machine."
          />
        ) : undefined
      }
      ListFooterComponent={
        online && !state.permissions.alerts ? <PermitNote missing="alerts" state={state} /> : undefined
      }
    />
  );
}
