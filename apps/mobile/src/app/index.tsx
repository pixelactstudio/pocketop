import { useRouter } from 'expo-router';
import { useState } from 'react';
import { FlatList, Pressable, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ago, percentage } from '@/lib/format';
import { fullest, percent } from '@/lib/live';
import { useMachines, useMachineState, type Entry } from '@/machines';
import { Button, Icon, Meter, Notice, Search, styles as shared, Text } from '@/ui/kit';
import { useNow } from '@/ui/now';
import { useColors } from '@/ui/theme';

const NEEDS = { cpu: true, memory: true, disks: true };

export default function Machines() {
  const entries = useMachines();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const [search, setSearch] = useState('');
  const [tag, setTag] = useState<string | null>(null);

  const tags = [...new Set(entries.flatMap(({ machine }) => machine.tags))].sort();
  const activeTag = tag !== null && tags.includes(tag) ? tag : null;
  const words = search.trim().toLowerCase();
  const visible = entries
    .filter(({ machine }) => !activeTag || machine.tags.includes(activeTag))
    .filter(({ machine }) => [machine.name, ...machine.tags].some((text) => text.toLowerCase().includes(words)))
    .sort((a, b) => a.machine.name.localeCompare(b.machine.name));

  if (entries.length === 0) {
    return (
      <View style={[shared.grow, styles.empty, { paddingBottom: insets.bottom + 12 }]}>
        <Notice
          icon="computer"
          title="No machines yet"
          text="Run “pocketop pair” on a machine with Pocketop. It shows a QR code to scan here."
        >
          <Button kind="filled" icon="add" label="Add a machine" onPress={() => router.push('/pair')} />
        </Notice>
        <BackgroundNote />
      </View>
    );
  }

  return (
    <View style={shared.grow}>
      <FlatList
        data={visible}
        keyExtractor={({ machine }) => machine.fingerprint}
        renderItem={({ item }) => <MachineCard entry={item} />}
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={[shared.content, { paddingBottom: insets.bottom + 96 }]}
        ListHeaderComponent={
          entries.length > 1 ? (
            <View style={styles.header}>
              <Search label="Search machines and tags" value={search} onChange={setSearch} />
              {tags.length > 0 ? <Tags tags={tags} active={activeTag} onChange={setTag} /> : null}
            </View>
          ) : undefined
        }
        ListEmptyComponent={
          <Notice icon="search" title="Nothing found" text="No machine has this name or tag." />
        }
        ListFooterComponent={<BackgroundNote />}
      />
      <View style={[styles.add, { bottom: insets.bottom + 16 }]}>
        <Button kind="filled" icon="add" label="Add a machine" onPress={() => router.push('/pair')} />
      </View>
    </View>
  );
}

/** Where people look when they expect a notification. */
function BackgroundNote() {
  return (
    <Text size="small" color="muted" style={[shared.center, styles.note]}>
      This app is connected only while it is open and sends no notifications. To hear about alerts at any
      time, set up a receiver such as ntfy or Telegram in the Pocketop config on the machine.
    </Text>
  );
}

function Tags({ tags, active, onChange }: { tags: string[]; active: string | null; onChange: (tag: string | null) => void }) {
  const colors = useColors();
  return (
    <View style={styles.tags}>
      {tags.map((tag) => {
        const selected = tag === active;
        return (
          <Pressable
            key={tag}
            accessibilityRole="checkbox"
            accessibilityState={{ checked: selected }}
            accessibilityLabel={`Only machines with the tag ${tag}`}
            hitSlop={{ top: 6, bottom: 6 }}
            onPress={() => onChange(selected ? null : tag)}
            style={[styles.filter, { borderColor: colors.line }, selected && { backgroundColor: colors.tint }]}
          >
            <Text color={selected ? 'accent' : 'muted'}>{tag}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

function MachineCard({ entry: { machine, connection } }: { entry: Entry }) {
  const router = useRouter();
  const colors = useColors();
  const { status, problem, live, alerts } = useMachineState(connection, NEEDS);
  const now = useNow();
  const online = status === 'online';

  const disk = fullest(live);
  const numbers: [string, number | null][] = [
    ['CPU', live.cpu ? live.cpu.usage : null],
    ['Memory', live.memory ? percent(live.memory.used, live.memory.total) : null],
    // The last part of the path is the one that tells disks apart.
    [`Disk ${disk ? (disk.mount.split(/[\\/]/).findLast(Boolean) ?? disk.mount) : ''}`, disk ? disk.percent : null],
  ];
  const seen = machine.lastSeen === null ? '' : `, last seen ${ago(machine.lastSeen, now)}`;
  const state = {
    online: 'Online',
    connecting: 'Connecting…',
    off: 'Not connected',
    offline: `Offline${seen}`,
    refused: `Refused${seen}`,
  }[status];
  const critical = alerts.some(({ severity }) => severity === 'critical');

  return (
    <View style={styles.clip}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={[
          machine.name,
          state,
          ...(online ? numbers.map(([name, value]) => `${name} ${value === null ? '' : percentage(value)}`) : []),
          ...(online ? alerts.map(({ message }) => `Alert: ${message}`) : []),
          ...(problem ? [problem] : []),
        ].join('. ')}
        android_ripple={{ color: colors.ripple }}
        onPress={() => router.push({ pathname: '/machine/[id]', params: { id: machine.fingerprint } })}
        style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.line }]}
      >
        <View style={shared.between}>
          <Text size="title" numberOfLines={1} style={shared.grow}>
            {machine.name}
          </Text>
          <View style={shared.row}>
            <Icon
              name={online ? 'check_circle' : status === 'connecting' ? 'sync' : 'cloud_off'}
              color={online ? colors.good : colors.muted}
              size={16}
            />
            <Text size="small" color="muted">
              {state}
            </Text>
          </View>
        </View>
        {online ? (
          <View style={styles.numbers}>
            {numbers.map(([name, value]) => (
              <View key={name} style={styles.number}>
                <Text size="small" color="muted" numberOfLines={1}>
                  {name}
                </Text>
                <Text size="title">{value === null ? '–' : percentage(value)}</Text>
                <Meter percent={value ?? 0} />
              </View>
            ))}
          </View>
        ) : null}
        {online && alerts[0] ? (
          <View style={shared.row}>
            <Icon
              name={critical ? 'error' : 'warning'}
              color={critical ? colors.critical : colors.warning}
              size={18}
            />
            <Text size="small" numberOfLines={2} style={shared.grow}>
              {alerts[0].message}
              {alerts.length > 1 ? ` and ${alerts.length - 1} more` : ''}
            </Text>
          </View>
        ) : null}
        {problem ? (
          <Text size="small" color="muted" numberOfLines={2}>
            {problem}
          </Text>
        ) : null}
        {machine.tags.length > 0 ? (
          <Text size="small" color="muted" numberOfLines={1}>
            {machine.tags.join(' · ')}
          </Text>
        ) : null}
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  empty: { justifyContent: 'space-between' },
  header: { gap: 12, paddingBottom: 4 },
  tags: { flexDirection: 'row', flexWrap: 'wrap', gap: 8 },
  filter: { minHeight: 36, borderRadius: 18, borderWidth: 1, paddingHorizontal: 14, justifyContent: 'center' },
  clip: { borderRadius: 16, overflow: 'hidden' },
  card: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 16, gap: 12 },
  numbers: { flexDirection: 'row', gap: 16 },
  number: { flex: 1, gap: 2 },
  add: { position: 'absolute', right: 16, borderRadius: 24, elevation: 3 },
  note: { padding: 16 },
});
