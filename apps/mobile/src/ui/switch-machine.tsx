// The sheet that opens from the name of a machine, and the lines of machines that it shares with the
// list of machines.
import { useRouter, useSegments } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { matching, tagsOf, type Listed } from '@pocketop/client/order.ts';

import { useMachines, type Entry } from '@/machines';
import { Chips } from './button.tsx';
import { ROW_NEEDS, useGlance, useListed } from './glance.ts';
import { Spark } from './graphs/spark.tsx';
import { useEntry } from './machine.tsx';
import { MachineRowSmall, type Beside, type Move } from './machine-row.tsx';
import { SheetOverPage } from './sheet.tsx';

/** A machine where many stand below each other. */
export function SmallRow({
  entry,
  chosen = false,
  beside,
  onPress,
  onLongPress,
  onMove,
}: {
  entry: Entry;
  chosen?: boolean;
  beside?: Beside;
  onPress: () => void;
  onLongPress?: () => void;
  onMove?: Move;
}) {
  const at = useGlance(entry, ROW_NEEDS);
  const live = at.state !== 'offline' && at.state !== 'refused' && at.state !== 'connecting';
  const values = [at.memory && `Memory ${at.memory}`, at.disk && `disk ${at.disk.value}`].filter(Boolean).join(', ');
  return (
    <MachineRowSmall
      name={entry.machine.name}
      state={at.state}
      cpu={at.cpu}
      system={at.system}
      alert={at.alert}
      chosen={chosen}
      summary={at.front?.message ?? at.words ?? (live ? values : 'Connecting')}
      beside={beside}
      graph={<Spark points={at.points} range={at.range} width={beside?.width ?? 72} height={36} />}
      onPress={onPress}
      onLongPress={onLongPress}
      onMove={onMove}
    />
  );
}

/** `All 5, desk 1, home 2`. Nothing without tags. */
export function TagChips({
  machines,
  tag,
  onChange,
  top,
  bottom,
}: {
  machines: Listed[];
  /** Null for all. */
  tag: string | null;
  onChange: (tag: string | null) => void;
  top?: number;
  bottom?: number;
}) {
  const tags = tagsOf(machines).filter((one) => one.tag !== 'All');
  if (tags.length === 0) return null;
  return (
    <Chips
      label="Tag"
      options={['All', ...tags.map((one) => one.tag)]}
      counts={Object.fromEntries([['All', machines.length], ...tags.map((one) => [one.tag, one.machines])])}
      value={tag ?? 'All'}
      onChange={(value) => onChange(value === 'All' ? null : value)}
      top={top}
      bottom={bottom}
    />
  );
}

export function SwitchMachine({ visible, onClose }: { visible: boolean; onClose: () => void }) {
  return (
    <SheetOverPage first visible={visible} title="Machines" onClose={onClose}>
      <Choices onClose={onClose} />
    </SheetOverPage>
  );
}

function Choices({ onClose }: { onClose: () => void }) {
  const { machine } = useEntry();
  const router = useRouter();
  const segments: string[] = useSegments();
  const [tag, setTag] = useState<string | null>(null);
  const machines = useListed(useMachines());
  const visible = tag === null ? machines : matching(machines, '').filter((one) => one.tags.includes(tag));

  const open = (id: string) => {
    onClose();
    if (id === machine.fingerprint) return;
    // The same tab of the other machine.
    const tab = segments.find((part) => ['history', 'running', 'alerts'].includes(part));
    router.replace({ pathname: tab ? `/machine/[id]/${tab}` : '/machine/[id]', params: { id } });
  };

  return (
    <View>
      <TagChips machines={machines} tag={tag} onChange={setTag} top={0} bottom={8} />
      <View style={styles.rows}>
        {visible.map(({ entry }) => (
          <SmallRow
            key={entry.machine.fingerprint}
            entry={entry}
            chosen={entry.machine.fingerprint === machine.fingerprint}
            onPress={() => open(entry.machine.fingerprint)}
          />
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({ rows: { paddingBottom: 4 } });
