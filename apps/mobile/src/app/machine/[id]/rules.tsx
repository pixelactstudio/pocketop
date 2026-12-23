import { useRouter } from 'expo-router';
import { FlatList, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { describe } from '@/lib/rules';
import { useMachineState } from '@/machines';
import { Button, Notice, Row, styles as shared } from '@/ui/kit';
import { ConnectionNote, MachineRoute, OldNote, PermitNote, useAnswer, useEntry } from '@/ui/machine';

export default function Route() {
  return (
    <MachineRoute>
      <Rules />
    </MachineRoute>
  );
}

function Rules() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection);
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const online = state.status === 'online';
  const rules = useAnswer(state.old ? null : `rules ${state.edits}`, online, () => connection.rules());
  if (state.old) return <OldNote />;

  const open = (name?: string) =>
    router.push({ pathname: '/machine/[id]/rule', params: { id: machine.fingerprint, name } });
  return (
    <FlatList
      data={rules.data ?? []}
      keyExtractor={({ settings }) => settings.name}
      renderItem={({ item }) => (
        <Row
          icon={item.on ? 'notifications' : 'notifications_off'}
          title={item.settings.name}
          text={describe(item)}
          onPress={() => open(item.settings.name)}
        />
      )}
      contentContainerStyle={{ paddingBottom: insets.bottom + 16 }}
      refreshing={rules.loading && rules.data !== null}
      onRefresh={rules.reload}
      ListHeaderComponent={
        <View style={shared.content}>
          {online ? null : <ConnectionNote state={state} empty={rules.data === null} />}
          {online && state.permissions.alerts ? (
            <Button kind="filled" icon="add" label="Add a rule" onPress={() => open()} />
          ) : null}
          {rules.data?.length && rules.error ? <Notice icon="error" title="The rules are not up to date" text={rules.error} /> : null}
        </View>
      }
      ListEmptyComponent={
        rules.error ? (
          <Notice icon="error" title="The rules did not arrive" text={rules.error} />
        ) : rules.loading ? (
          <Notice busy title="Reading the rules…" />
        ) : rules.data ? (
          <Notice icon="rule" title="There are no rules" text="This machine watches for nothing." />
        ) : undefined
      }
      ListFooterComponent={
        online && !state.permissions.alerts ? <PermitNote missing="alerts" state={state} /> : undefined
      }
    />
  );
}
