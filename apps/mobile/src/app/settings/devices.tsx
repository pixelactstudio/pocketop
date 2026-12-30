// All that gets into the machines, such as a lost phone or an old computer, and takes it out of all.
import { useState } from 'react';
import { StyleSheet, ToastAndroid, View } from 'react-native';
import { everywhere, removeEverywhere, type Everywhere, type Place } from '@pocketop/client/devices.ts';
import { ago, listed } from '@pocketop/client/format.ts';
import { readable } from '@pocketop/client/rules.ts';
import type { Device } from '@pocketop/protocol';

import { removable } from '@/lib/sharing';
import { useMachines } from '@/machines';
import { Result } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { useGoBack } from '@/ui/choosing';
import { useListed } from '@/ui/glance';
import { useAnswer } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { Page } from '@/ui/page';
import { Unreached, useReach } from '@/ui/reach';
import { FactRow, ListRow, SectionTitle } from '@/ui/rows';
import { Question, Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

export default function Devices() {
  const back = useGoBack();
  return (
    <Page top={<TopBar title="Devices" onBack={back} />}>
      <List />
    </Page>
  );
}

type Asked = { place: Place; devices: Device[] | null; why: string };

const seenOf = ({ online, lastSeen }: Everywhere, now: number) =>
  online ? 'Online' : lastSeen ? ago(lastSeen, now) : 'Not yet';

const machinesOf = ({ places }: Pick<Everywhere, 'places'>) => [...new Set(places.map(({ place }) => place.name))];

function List() {
  const reach = useReach(useListed(useMachines()).map(({ entry }) => entry));
  const ready = reach.filter(({ why }) => !why).map(({ entry }) => entry);
  const key = ready.map(({ machine }) => machine.fingerprint).join(' ');
  const answer = useAnswer(key || null, true, () =>
    Promise.all(
      ready.map(async ({ machine, connection }): Promise<Asked> => {
        const place = { id: machine.fingerprint, name: machine.name, connection };
        try {
          return { place, devices: await connection.devices(), why: '' };
        } catch (error) {
          return { place, devices: null, why: error instanceof Error ? error.message : String(error) };
        }
      }),
    ),
  );
  const [chosen, setChosen] = useState<Everywhere | null>(null);
  const [open, setOpen] = useState(false);
  const now = useNow();

  const asked = answer.data ?? [];
  const devices = everywhere(asked.flatMap(({ place, devices }) => (devices ? [{ place, devices }] : [])));
  const failed = asked.filter(({ devices }) => !devices);
  const unreached = reach.filter(({ why }) => why);
  const notAsked = [...failed.map(({ place }) => place.name), ...unreached.map(({ entry }) => entry.machine.name)];

  return (
    <>
      <Sheet>
        <View>
          <Text kind="paragraph" color="textQuiet" style={styles.text}>
            All that get into your machines. Remove what is lost or no longer yours.
          </Text>
          {devices.map((device) => (
            <ListRow
              key={device.name}
              icon="laptop"
              title={device.name}
              second={`On ${listed(machinesOf(device))}`}
              value={device.own ? 'This phone' : seenOf(device, now)}
              onPress={() => {
                setChosen(device);
                setOpen(true);
              }}
            />
          ))}
          {answer.loading && !answer.data ? <Result kind="working" text="Asking your machines" /> : null}
        </View>
        {notAsked.length > 0 ? (
          <View>
            <SectionTitle title="Not asked" />
            <Text kind="paragraph" style={styles.text}>
              A device may still get in there.
            </Text>
            {failed.map(({ place, why }) => (
              <Result key={place.id} kind="wrong" text={`${place.name}: ${why}`} />
            ))}
            {unreached.map(({ entry, why }) => (
              <Unreached key={entry.machine.fingerprint} entry={entry} why={why!} />
            ))}
          </View>
        ) : null}
      </Sheet>
      <SheetOverPage visible={open} title={chosen?.name ?? ''} onClose={() => setOpen(false)}>
        {chosen ? (
          <One
            key={chosen.name}
            device={chosen}
            notAsked={notAsked}
            onRemoved={answer.reload}
            onClose={() => setOpen(false)}
          />
        ) : null}
      </SheetOverPage>
    </>
  );
}

/** One device, and removing it, which asks first. */
function One({
  device,
  notAsked,
  onRemoved,
  onClose,
}: {
  device: Everywhere;
  notAsked: string[];
  onRemoved: () => void;
  onClose: () => void;
}) {
  const [step, setStep] = useState<'facts' | 'asking' | 'busy'>('facts');
  const [left, setLeft] = useState<{ name: string; why: string }[]>([]);
  const now = useNow();
  const places = removable(device);
  const from = places.filter(({ stays }) => !stays);
  const names = machinesOf({ places: from });

  const remove = async () => {
    setStep('busy');
    const failed = await removeEverywhere({ ...device, places });
    onRemoved();
    if (failed.length > 0) return setLeft(failed);
    ToastAndroid.show(`Removed ${device.name}`, ToastAndroid.LONG);
    onClose();
  };

  if (left.length > 0) {
    return (
      <View style={styles.gap}>
        <Text kind="paragraph" style={styles.text}>
          It was not removed everywhere.
        </Text>
        {left.map(({ name, why }, index) => (
          // Two machines can have the same name.
          <Result key={index} kind="wrong" text={`${name}: ${readable(why)}`} />
        ))}
        <View style={styles.inset}>
          <Button kind="quiet" label="Close" onPress={onClose} />
        </View>
      </View>
    );
  }
  if (step !== 'facts') {
    const missed = notAsked.length > 0 ? ` Not asked, so it may still get in: ${listed(notAsked)}.` : '';
    return (
      <Question
        text={`Remove it from ${listed(names)}? To get in there again, it has to be added again.${missed}`}
        action={{ label: 'Remove', kind: 'danger', working: step === 'busy', onPress: remove }}
        onCancel={onClose}
      />
    );
  }
  return (
    <View>
      <FactRow name="Machines" value={listed(machinesOf(device))} />
      <FactRow name="Last seen" value={device.own ? 'This phone' : seenOf(device, now)} />
      {device.person ? <FactRow name="Person" value={device.person} /> : null}
      {device.own ? (
        <Text kind="paragraph" style={styles.text}>
          This is this phone. It cannot be removed here, so that you do not lock yourself out.
          {places.length > 0 ? ' Another device with the same name can.' : ''}
        </Text>
      ) : null}
      {places.map(({ place, device: { id }, stays }) =>
        stays ? (
          <Text key={`${place.id} ${id}`} kind="paragraph" style={styles.text}>
            {stays}
          </Text>
        ) : null,
      )}
      {from.length > 0 ? (
        <View style={styles.inset}>
          <Button kind="dangerQuiet" label={device.own ? 'Remove the other one' : 'Remove'} onPress={() => setStep('asking')} />
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  text: { paddingHorizontal: space.margin, paddingVertical: 4 },
  inset: { paddingHorizontal: space.margin, paddingTop: 16 },
  gap: { gap: 4 },
});
