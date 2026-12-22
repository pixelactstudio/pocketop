import { useRouter } from 'expo-router';
import { memo, useRef, useState } from 'react';
import { FlatList, Pressable, StyleSheet, View } from 'react-native';
import type { Process } from '@pocketop/protocol';

import { bytes, percentage, rate } from '@/lib/format';
import { useMachineState } from '@/machines';
import { Choice, Notice, Search, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, useEntry } from '@/ui/machine';
import { useColors } from '@/ui/theme';

const NEEDS = { processes: true };
const ROW_HEIGHT = 60;

const network = (process: Process) =>
  process.downRate === null && process.upRate === null ? null : (process.downRate ?? 0) + (process.upRate ?? 0);

const cpu = (process: Process) => percentage(process.cpu);
const memory = (process: Process) => bytes(process.memory);

/** How to order the processes, and which two numbers to show then. */
const SORTS = {
  CPU: { by: (process: Process) => process.cpu, first: cpu, second: memory },
  Memory: { by: (process: Process) => process.memory, first: memory, second: cpu },
  Disk: {
    by: (process: Process) => process.readRate + process.writeRate,
    first: (process: Process) => rate(process.readRate + process.writeRate),
    second: cpu,
  },
  Network: {
    by: (process: Process) => network(process) ?? -1,
    first: (process: Process) => {
      const value = network(process);
      return value === null ? 'unknown' : rate(value);
    },
    second: cpu,
  },
  Name: { by: null, first: cpu, second: memory },
};
type Sort = keyof typeof SORTS;

function select(processes: Process[], search: string, sort: Sort): Process[] {
  const words = search.trim().toLowerCase();
  const found = processes.filter(
    (process) =>
      words === '' ||
      String(process.pid) === words ||
      [process.name, process.command, process.user, process.service, process.container].some((text) =>
        text?.toLowerCase().includes(words),
      ),
  );
  const { by } = SORTS[sort];
  return found.sort((a, b) =>
    by ? by(b) - by(a) || a.pid - b.pid : compare(a.name.toLowerCase(), b.name.toLowerCase()) || a.pid - b.pid,
  );
}

/** Much faster than `localeCompare`, which matters for hundreds of rows per second. */
const compare = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

export default function Processes() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const router = useRouter();
  const [search, setSearch] = useState('');
  const [sort, setSort] = useState<Sort>('CPU');

  // Rows do not move away under the finger: the list rests while it scrolls.
  const [held, setHeld] = useState<Process[] | null>(null);
  const release = useRef<ReturnType<typeof setTimeout>>(undefined);
  const hold = () => {
    clearTimeout(release.current);
    setHeld((before) => before ?? state.live.processes);
  };
  const letGo = () => {
    clearTimeout(release.current);
    release.current = setTimeout(() => setHeld(null), 250);
  };

  const processes = held ?? state.live.processes;
  const rows = select(processes, search, sort);

  return (
    <View style={shared.grow}>
      <View style={styles.header}>
        <Search label="Search name, user, service or PID" value={search} onChange={setSearch} />
        <Choice label="Sort by" options={Object.keys(SORTS) as Sort[]} value={sort} onChange={setSort} />
      </View>
      <FlatList
        data={rows}
        keyExtractor={(process) => String(process.pid)}
        renderItem={({ item }) => (
          <Row
            process={item}
            sort={sort}
            onPress={({ pid, started }) =>
              router.push({
                pathname: '/machine/[id]/process',
                params: { id: machine.fingerprint, pid, started },
              })
            }
          />
        )}
        getItemLayout={(_, index) => ({ length: ROW_HEIGHT, offset: ROW_HEIGHT * index, index })}
        initialNumToRender={14}
        maxToRenderPerBatch={14}
        windowSize={7}
        keyboardShouldPersistTaps="handled"
        onScrollBeginDrag={hold}
        onScrollEndDrag={letGo}
        onMomentumScrollBegin={hold}
        onMomentumScrollEnd={letGo}
        ListEmptyComponent={
          processes.length > 0 ? (
            <Notice icon="search" title="Nothing found" text="No running process matches the search." />
          ) : (
            <ConnectionNote state={state} empty />
          )
        }
      />
    </View>
  );
}

const Row = memo(function Row({
  process,
  sort,
  onPress,
}: {
  process: Process;
  sort: Sort;
  onPress: (process: Process) => void;
}) {
  const colors = useColors();
  const { first, second } = SORTS[sort];
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${process.name}, CPU ${cpu(process)}, memory ${memory(process)}`}
      android_ripple={{ color: colors.ripple }}
      onPress={() => onPress(process)}
      style={styles.row}
    >
      <View style={shared.grow}>
        <Text strong numberOfLines={1}>
          {process.name}
        </Text>
        <Text size="small" color="muted" numberOfLines={1}>
          {[process.user, process.container ?? process.service].filter(Boolean).join(' · ')}
        </Text>
      </View>
      <View style={styles.numbers}>
        <Text>{first(process)}</Text>
        <Text size="small" color="muted">
          {second(process)}
        </Text>
      </View>
    </Pressable>
  );
});

const styles = StyleSheet.create({
  header: { padding: 12, gap: 12 },
  row: { height: ROW_HEIGHT, flexDirection: 'row', alignItems: 'center', paddingHorizontal: 16, gap: 12 },
  numbers: { alignItems: 'flex-end' },
});
