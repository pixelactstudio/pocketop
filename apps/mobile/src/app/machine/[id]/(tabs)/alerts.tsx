import { FlatList, StyleSheet, View } from 'react-native';
import type { Alert, Event, Severity } from '@pocketop/protocol';

import { moment } from '@/lib/format';
import { useMachineState } from '@/machines';
import { Card, Icon, Notice, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { useColors } from '@/ui/theme';

const DAYS = 7;
const MOST = 200;

export default function Alerts() {
  const { connection } = useEntry();
  const colors = useColors();
  const state = useMachineState(connection);
  const { alerts, status } = state;
  // The events include that an alert fired or was resolved, so a change means there are new ones.
  const key = `events ${alerts.map(({ rule, subject, since }) => `${rule} ${subject} ${since}`).join()}`;
  const events = useAnswer(key, status === 'online', () => {
    const to = Date.now();
    return connection.events({ from: to - DAYS * 86_400_000, to }, MOST);
  });

  return (
    <FlatList
      data={events.data ?? []}
      keyExtractor={(event, index) => `${event.time} ${event.kind} ${event.subject} ${index}`}
      renderItem={({ item }) => <EventRow event={item} />}
      contentContainerStyle={styles.list}
      refreshing={events.loading && events.data !== null}
      onRefresh={events.reload}
      ListHeaderComponent={
        <View style={styles.header}>
          {status === 'online' ? null : <ConnectionNote state={state} empty={events.data === null} />}
          {alerts.length > 0 ? (
            <Card title={alerts.length === 1 ? '1 alert is firing' : `${alerts.length} alerts are firing`}>
              {alerts.map((alert) => (
                <AlertRow key={`${alert.rule} ${alert.subject}`} alert={alert} />
              ))}
            </Card>
          ) : status === 'online' ? (
            <Card>
              <View accessible style={shared.row}>
                <Icon name="check_circle" color={colors.good} />
                <Text>No alert is firing</Text>
              </View>
            </Card>
          ) : null}
          <Text size="small" color="muted" style={styles.note}>
            This app sends no notifications. To hear about alerts while it is closed, set up a receiver such as
            ntfy, Telegram or email in the Pocketop config on the machine.
          </Text>
          <Text strong accessibilityRole="header" style={styles.note}>
            Events of the last {DAYS} days
          </Text>
        </View>
      }
      ListEmptyComponent={
        events.error ? (
          <Notice icon="error" title="The events did not arrive" text={events.error} />
        ) : events.loading ? (
          <Notice busy title="Reading the events…" />
        ) : events.data ? (
          <Notice icon="event_note" title="Nothing happened" />
        ) : undefined
      }
    />
  );
}

function SeverityIcon({ severity }: { severity: Severity }) {
  const colors = useColors();
  switch (severity) {
    case 'critical':
      return <Icon name="error" color={colors.critical} size={20} />;
    case 'warning':
      return <Icon name="warning" color={colors.warning} size={20} />;
    default:
      return <Icon name="info" size={20} />;
  }
}

function AlertRow({ alert }: { alert: Alert }) {
  const now = useNow();
  return (
    <View accessible accessibilityLabel={`${alert.severity}: ${alert.message}`} style={styles.alert}>
      <SeverityIcon severity={alert.severity} />
      <View style={shared.grow}>
        <Text>{alert.message}</Text>
        <Text size="small" color="muted">
          {alert.rule} · since {moment(alert.since, now)}
        </Text>
      </View>
    </View>
  );
}

function EventRow({ event }: { event: Event }) {
  const now = useNow();
  return (
    <View accessible style={styles.event}>
      <SeverityIcon severity={event.severity} />
      <View style={shared.grow}>
        <Text>{event.message}</Text>
        <Text size="small" color="muted">
          {[event.subject, moment(event.time, now)].filter(Boolean).join(' · ')}
        </Text>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  list: { paddingBottom: 16 },
  header: { padding: 12, gap: 12 },
  note: { paddingHorizontal: 4 },
  alert: { flexDirection: 'row', gap: 12 },
  event: { flexDirection: 'row', gap: 12, paddingHorizontal: 16, paddingVertical: 8 },
});
