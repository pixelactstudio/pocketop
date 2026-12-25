import { useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import { DEFAULTS, LOCK_AFTER, lockTitle, type LockAfter, type Settings } from '@/lib/settings';
import { changeSettings, getSettings, useSettings } from '@/settings';
import { OptionRow } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Switch } from '@/ui/controls';
import { InSettings } from '@/ui/notes';
import { Page } from '@/ui/page';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useBack } from '@/ui/use-back';

import phone from '../../../modules/pocketop-phone';

export default function LockSettings() {
  const router = useRouter();
  const settings = useSettings();
  const [canLock, setCanLock] = useState(() => phone.canLock());
  useBack(() => setCanLock(phone.canLock()));
  const on = settings.lock && canLock;

  const change = (parts: Partial<Settings>) => {
    changeSettings(parts);
    const now = getSettings();
    phone.setLock(now.lock, now.lockAfter, now.hide).catch(console.warn);
  };
  /** Asks first, also when it is turned on: so it surely can be opened again. */
  const ask = async (title: string, parts: Partial<Settings>) => {
    if (await phone.unlock(title)) change(parts);
  };
  const choose = (lockAfter: LockAfter) => {
    // Somebody who holds the open phone must not be able to make it weaker.
    if (lockAfter > settings.lockAfter) ask('Lock later', { lockAfter }).catch(console.warn);
    else change({ lockAfter });
  };
  const turn = (lock: boolean) =>
    void (lock ? ask('Lock with fingerprint', { lock, hide: true }) : ask('Turn off the lock', { lock })).catch(
      console.warn,
    );

  return (
    <Page
      top={
        <TopBar
          title="Lock"
          onBack={() => router.back()}
          toggle={
            <View style={!canLock && styles.off}>
              <Switch on={on} label="Lock with fingerprint" disabled={!canLock} onChange={turn} />
            </View>
          }
        />
      }
    >
      <Sheet>
        <Text kind="paragraph" color="textQuiet" style={styles.says}>
          With the lock, Pocketop opens only with your fingerprint, your face or the PIN of the phone.
        </Text>
        {canLock ? null : (
          <InSettings
            title="This phone has no screen lock"
            texts={['The lock needs one: a PIN, a pattern or a password. After that, a fingerprint or a face works too.']}
            onPress={() => phone.openSecuritySettings()}
          />
        )}
        {on ? (
          <View>
            <SectionTitle title="When it locks" />
            {LOCK_AFTER.map((value) => (
              <OptionRow
                key={value}
                title={lockTitle(value)}
                second={value === DEFAULTS.lockAfter ? 'Comes with the app' : undefined}
                chosen={value === settings.lockAfter}
                onPress={() => choose(value)}
              />
            ))}
            <Text kind="secondLine" color="textQuiet" style={styles.note}>
              Counted from leaving the app. When the app was closed, it is always locked.
            </Text>
          </View>
        ) : null}
        {on ? (
          <View>
            <SectionTitle title="What others can see" />
            <ListRow
              icon="hidden"
              title="Hide in recent apps"
              second={phone.hidingForbidsScreenshots() ? 'Also forbids screenshots' : 'Its picture there stays empty'}
              toggle={{ on: settings.hide, onChange: (hide) => change({ hide }) }}
            />
            <ListRow
              icon="bell"
              title="Notifications on the lock screen"
              second="Set in Android"
              onPress={() => phone.openMessageSettings(null)}
            />
            <Text kind="secondLine" color="textQuiet" style={styles.note}>
              Widgets and notifications stay visible while the app is locked.
            </Text>
          </View>
        ) : null}
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({
  off: { opacity: 0.4 },
  says: { paddingHorizontal: space.margin, paddingTop: 8, paddingBottom: 12 },
  note: { paddingHorizontal: space.margin, paddingTop: 4 },
});
