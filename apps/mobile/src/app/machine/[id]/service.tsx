import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { Alert, ScrollView, ToastAndroid, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { bytes, moment } from '@/lib/format';
import { useMachineState } from '@/machines';
import { Button, Card, Fact, Icon, Notice, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, MachineRoute, PermitNote, useEntry } from '@/ui/machine';
import { serviceLook } from '@/ui/service';
import { useNow } from '@/ui/now';
import { useColors } from '@/ui/theme';

const NEEDS = { services: true };

export default function Route() {
  return (
    <MachineRoute>
      <ServiceDetails />
    </MachineRoute>
  );
}

function ServiceDetails() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const { name } = useLocalSearchParams<{ name: string }>();
  const insets = useSafeAreaInsets();
  const colors = useColors();
  const now = useNow();
  const [busy, setBusy] = useState(false);

  const { services } = state.live;
  const service = services.find((service) => service.name === name);
  const online = state.status === 'online';

  if (!service) {
    if (services.length === 0 || !online) return <ConnectionNote state={state} empty />;
    return <Notice icon="search" title="This service no longer exists" />;
  }

  const restart = async () => {
    setBusy(true);
    try {
      await connection.act({ type: 'restartService', name });
      ToastAndroid.show(`${name} was restarted`, ToastAndroid.SHORT);
    } catch (error) {
      Alert.alert(`${name} was not restarted`, error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };
  const ask = () =>
    Alert.alert(`Restart ${name}?`, `On ${machine.name}. It is not available until it is up again.`, [
      { text: 'Cancel', style: 'cancel' },
      { text: 'Restart', onPress: restart },
    ]);

  const { icon, color, text } = serviceLook(service.state);
  return (
    <ScrollView contentContainerStyle={[shared.content, { paddingBottom: insets.bottom + 16 }]}>
      {online ? null : <ConnectionNote state={state} empty={false} />}
      <Text size="headline" accessibilityRole="header">
        {name}
      </Text>
      {service.description ? <Text color="muted">{service.description}</Text> : null}
      <Card>
        <View accessible style={shared.row}>
          <Icon name={icon} color={colors[color]} size={20} />
          <Text strong>{text}</Text>
        </View>
        {service.since === null ? null : <Fact name="Since" value={moment(service.since, now)} />}
        {service.enabled === null ? null : (
          <Fact name="Starts with the system" value={service.enabled ? 'Yes' : 'No'} />
        )}
        {service.pid === null ? null : <Fact name="Process ID" value={String(service.pid)} />}
        {service.memory === null ? null : <Fact name="Memory" value={bytes(service.memory)} />}
        {service.restarts === null ? null : <Fact name="Restarts by itself" value={String(service.restarts)} />}
      </Card>
      {!online ? null : state.permissions.services ? (
        <Button kind="danger" icon="restart_alt" label="Restart service" busy={busy} onPress={ask} />
      ) : (
        <PermitNote missing="services" state={state} />
      )}
    </ScrollView>
  );
}
