import { Stack, useRouter } from 'expo-router';
import { NativeTabs } from 'expo-router/native-tabs';

import { useAlerts } from '@/machines';
import { IconButton } from '@/ui/kit';
import { MachineRoute, useEntry } from '@/ui/machine';
import { useColors } from '@/ui/theme';

export default function Layout() {
  return (
    <MachineRoute>
      <Tabs />
    </MachineRoute>
  );
}

function Tabs() {
  const { machine, connection } = useEntry();
  const alerts = useAlerts(connection);
  const router = useRouter();
  const colors = useColors();
  const label = { color: colors.muted, fontSize: 12 };

  return (
    <>
      <Stack.Screen
        options={{
          title: machine.name,
          headerRight: () => (
            <IconButton
              name="edit"
              label="Edit or remove this machine"
              onPress={() => router.push({ pathname: '/machine/[id]/edit', params: { id: machine.fingerprint } })}
            />
          ),
        }}
      />
      <NativeTabs
        backgroundColor={colors.surface}
        indicatorColor={colors.tint}
        rippleColor={colors.ripple}
        iconColor={{ default: colors.muted, selected: colors.accent }}
        labelStyle={{ default: label, selected: { ...label, color: colors.ink } }}
        labelVisibilityMode="labeled"
        badgeBackgroundColor={colors.critical}
        badgeTextColor="#ffffff"
        backBehavior="none"
      >
        <NativeTabs.Trigger name="index">
          <NativeTabs.Trigger.Icon md="monitoring" />
          <NativeTabs.Trigger.Label>Overview</NativeTabs.Trigger.Label>
        </NativeTabs.Trigger>
        <NativeTabs.Trigger name="history">
          <NativeTabs.Trigger.Icon md="history" />
          <NativeTabs.Trigger.Label>History</NativeTabs.Trigger.Label>
        </NativeTabs.Trigger>
        <NativeTabs.Trigger name="processes">
          <NativeTabs.Trigger.Icon md="memory" />
          <NativeTabs.Trigger.Label>Processes</NativeTabs.Trigger.Label>
        </NativeTabs.Trigger>
        <NativeTabs.Trigger name="services">
          <NativeTabs.Trigger.Icon md="manufacturing" />
          <NativeTabs.Trigger.Label>Services</NativeTabs.Trigger.Label>
        </NativeTabs.Trigger>
        <NativeTabs.Trigger name="alerts">
          <NativeTabs.Trigger.Icon md="notifications" />
          <NativeTabs.Trigger.Label>Alerts</NativeTabs.Trigger.Label>
          {alerts.length > 0 ? <NativeTabs.Trigger.Badge>{String(alerts.length)}</NativeTabs.Trigger.Badge> : null}
        </NativeTabs.Trigger>
      </NativeTabs>
    </>
  );
}
