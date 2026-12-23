import { useRouter } from 'expo-router';
import { FlatList, StyleSheet, View } from 'react-native';
import type { Alert, Event, Severity } from '@pocketop/protocol';

import { moment } from '@/lib/format';
import { useMachineState } from '@/machines';
import { Card, Icon, Notice, Row, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { useColors } from '@/ui/theme';

const DAYS = 7;
const MOST = 200;

export default function Alerts() {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const colors = useColors();
  const params = { id: machine.fingerprint };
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
          <View>
            <Row
              icon="rule"
              title="Alert rules"
              text="What this machine watches for"
              onPress={() => router.push({ pathname: '/machine/[id]/rules', params })}
            />
            <Row
              icon="send"
              title="Receivers"
              text="Who gets a message about an alert"
              onPress={() => router.push({ pathname: '/machine/[id]/receivers', params })}
            />
          </View>
          <Text size="small" color="muted" style={styles.note}>
            This app sends no notifications. To hear about alerts while it is closed, add a receiver such as ntfy,
            Telegram or email.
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
