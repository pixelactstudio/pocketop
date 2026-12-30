// The three dots of a machine, and what holding its row opens: rename, connect again, about, show it
// on another device, and remove, which asks first.
import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Alert } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { uptime } from '@pocketop/client/format.ts';

import { remove, sortAutomatically, useArranged } from '@/machines';
import { forgetReading, useReading } from '@/reading';
import { useStatus } from './glance.ts';
import { useAnswer, useEntry } from './machine.tsx';
import { ListRow } from './rows.tsx';
import { Question, SheetOverPage } from './sheet.tsx';
import { usePick } from './use-live.ts';

export function MachineMenu({ visible, onClose }: { visible: boolean; onClose: () => void }) {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const [asking, setAsking] = useState(false);
  const reading = useReading(machine.fingerprint);
  const arranged = useArranged();
  const online = useStatus(connection) === 'online';
  const { data: status } = useAnswer(visible ? 'status' : null, online, () => connection.status());
  const system = status?.system ?? reading?.system;
  // Of the machine, as below its overview: what the status says about a start is the agent's.
  const up = usePick(connection, ({ live }) => live.uptimeSecs);
  const sub = [system && clean(system), up > 0 && `up ${uptime(up)}`]
    .filter(Boolean)
    .join(', ');

  const close = () => {
    onClose();
    setAsking(false);
  };
  const open = (pathname: '/machine/[id]/edit' | '/machine/[id]/about' | '/settings/share') => {
    close();
    router.push({ pathname, params: { id: machine.fingerprint } });
  };
  const removeIt = () => {
    close();
    router.dismissTo('/');
    const id = machine.fingerprint;
    remove(id).catch((error: Error) =>
      Alert.alert('The key was not deleted', `The machine is removed from the list. ${error.message}`),
    );
    forgetReading(id);
  };

  return (
    <SheetOverPage
      visible={visible}
      title={asking ? `Remove ${machine.name}?` : machine.name}
      sub={asking ? undefined : sub}
      onClose={close}
    >
      {asking ? (
        <Question
          text={`This phone forgets the machine and deletes its key. To connect again, you have to pair again. ${machine.name} keeps this phone in its list until you run “pocketop devices revoke ${clean(machine.device)}” there.`}
          action={{ label: 'Remove', kind: 'danger', onPress: removeIt }}
          onCancel={close}
        />
      ) : (
        <>
          <ListRow icon="rename" title="Rename and tags" onPress={() => open('/machine/[id]/edit')} />
          <ListRow
            icon="restart"
            title="Connect again"
            arrow={false}
            onPress={() => {
              close();
              connection.stop();
              connection.start();
            }}
          />
          <ListRow icon="info" title="About this machine" onPress={() => open('/machine/[id]/about')} />
          <ListRow icon="share" title="Show on another device" onPress={() => open('/settings/share')} />
          {arranged ? (
            <ListRow
              icon="drag"
              title="Sort by alerts and name"
              arrow={false}
              onPress={() => {
                close();
                sortAutomatically();
              }}
            />
          ) : null}
          <ListRow icon="remove" title="Remove" danger arrow={false} onPress={() => setAsking(true)} />
        </>
      )}
    </SheetOverPage>
  );
}
