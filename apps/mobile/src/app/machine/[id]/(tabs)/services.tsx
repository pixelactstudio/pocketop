import { useRouter } from 'expo-router';
import { memo, useState } from 'react';
import { FlatList, Pressable, StyleSheet, View } from 'react-native';
import type { Service } from '@pocketop/protocol';

import { useMachineState } from '@/machines';
import { Choice, Icon, Notice, Search, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, useEntry } from '@/ui/machine';
import { serviceLook } from '@/ui/service';
import { useColors } from '@/ui/theme';

const NEEDS = { services: true };
const ROW_HEIGHT = 60;
const FILTERS = ['All', 'Running', 'Failed', 'Stopped'] as const;
type Filter = (typeof FILTERS)[number];

export default function Services() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const router = useRouter();
  const [search, setSearch] = useState('');
  const [filter, setFilter] = useState<Filter>('All');

  const { services } = state.live;
  const words = search.trim().toLowerCase();
  const rows = services
    .filter((service) => filter === 'All' || service.state === filter.toLowerCase())
    .filter(({ name, description }) => [name, description].some((text) => text.toLowerCase().includes(words)))
    // What failed is why most people come here.
    .sort((a, b) => Number(b.state === 'failed') - Number(a.state === 'failed') || (a.name < b.name ? -1 : 1));

  return (
    <View style={shared.grow}>
      <View style={styles.header}>
        <Search label="Search services" value={search} onChange={setSearch} />
        <Choice label="Show" options={FILTERS} value={filter} onChange={setFilter} />
      </View>
      <FlatList
        data={rows}
        keyExtractor={(service) => service.name}
        renderItem={({ item }) => (
          <Row
            service={item}
            onPress={(name) =>
              router.push({ pathname: '/machine/[id]/service', params: { id: machine.fingerprint, name } })
            }
          />
        )}
        getItemLayout={(_, index) => ({ length: ROW_HEIGHT, offset: ROW_HEIGHT * index, index })}
        keyboardShouldPersistTaps="handled"
        ListEmptyComponent={
          services.length > 0 ? (
            <Notice icon="search" title="Nothing found" text="No service matches." />
          ) : (
            <ConnectionNote state={state} empty />
          )
        }
      />
    </View>
  );
}

const Row = memo(function Row({ service, onPress }: { service: Service; onPress: (name: string) => void }) {
  const colors = useColors();
  const { icon, color, text } = serviceLook(service.state);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${service.name}, ${text}. ${service.description}`}
      android_ripple={{ color: colors.ripple }}
      onPress={() => onPress(service.name)}
      style={styles.row}
    >
      <Icon name={icon} color={colors[color]} size={20} />
      <View style={shared.grow}>
        <Text strong numberOfLines={1} ellipsizeMode="middle">
          {service.name}
        </Text>
        <Text size="small" color="muted" numberOfLines={1}>
          {service.description}
        </Text>
      </View>
      <Text size="small" color="muted">
        {text}
      </Text>
    </Pressable>
  );
});

const styles = StyleSheet.create({
  header: { padding: 12, gap: 12 },
  row: { height: ROW_HEIGHT, flexDirection: 'row', alignItems: 'center', paddingHorizontal: 16, gap: 12 },
});
