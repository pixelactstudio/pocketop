// What the drives below a disk say about themselves, on the page of the disk.
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { healthFacts } from '@pocketop/client/measures.ts';
import type { DiskHealth } from '@pocketop/protocol';

import { FactRow, SectionTitle } from './rows.tsx';

export function DiskHealthFacts({ health, level }: {
  health: DiskHealth | null | undefined;
  /** Of the agent: an older one does not send it. */
  level: number;
}) {
  return (
    <View>
      <SectionTitle title="Health" note={health ? health.drives.map(clean).join(', ') : undefined} />
      {healthFacts(health, level).map((fact) => (
        <FactRow key={fact.name} {...fact} sign={fact.name === 'State' && health?.failing ? 'critical' : undefined} />
      ))}
    </View>
  );
}
