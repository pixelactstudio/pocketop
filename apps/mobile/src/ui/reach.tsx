// Which machines can be asked to let a device in, and the row of one that cannot.
import { useState, useSyncExternalStore } from 'react';
import { View } from 'react-native';

import { whyNot, type WhyNot } from '../lib/sharing.ts';
import type { Entry } from '../machines.ts';
import { OfMachine } from './machine.tsx';
import { MayNot } from './page.tsx';
import { ListRow } from './rows.tsx';

/** Renders again when a machine comes, goes or gives the right, not with each value. */
export function useReach(entries: Entry[]): { entry: Entry; why: WhyNot | null }[] {
  const all = useSyncExternalStore(
    (listener) => {
      const stops = entries.map(({ connection }) => connection.subscribe(listener));
      return () => stops.forEach((stop) => stop());
    },
    () => entries.map(({ connection }) => whyNot(connection.state) ?? '').join(','),
  ).split(',');
  return entries.map((entry, index) => ({ entry, why: (all[index] || null) as WhyNot | null }));
}

const SAYS = {
  off: ['offline', 'Not connected'],
  connecting: ['offline', 'Connecting'],
  old: ['updates', 'Update Pocketop there first'],
  right: ['info', 'Not allowed. Tap to see how'],
} as const;

/** Says why not. A missing right opens to the command that gives it, at once where it is `alone`. */
export function Unreached({ entry, why, alone = false }: { entry: Entry; why: WhyNot; alone?: boolean }) {
  const [open, setOpen] = useState(alone);
  const [icon, words] = SAYS[why];
  return (
    <View>
      <ListRow
        icon={icon}
        title={entry.machine.name}
        second={words}
        arrow={false}
        onPress={why === 'right' ? () => setOpen(!open) : undefined}
      />
      {why === 'right' && open ? (
        <OfMachine entry={entry}>
          <MayNot missing="invite" state={entry.connection.state} />
        </OfMachine>
      ) : null}
    </View>
  );
}
