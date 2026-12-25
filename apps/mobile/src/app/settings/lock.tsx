import { useRouter } from 'expo-router';
import { useState } from 'react';
import { View } from 'react-native';

import { LOCK_AFTER, lockTitle, type LockAfter, type Settings } from '@/lib/settings';
import { changeSettings, getSettings, useSettings } from '@/settings';
import { OptionRow } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Page } from '@/ui/page';
import { ListRow } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { useBack } from '@/ui/use-back';

import phone from '../../../modules/pocketop-phone';

export default function LockSettings() {
  const router = useRouter();
  const settings = useSettings();
  const [choosing, setChoosing] = useState(false);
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
    setChoosing(false);
    // Somebody who holds the open phone must not be able to make it weaker.
    if (lockAfter > settings.lockAfter) ask('Lock later', { lockAfter }).catch(console.warn);
    else change({ lockAfter });
  };

  return (
    <Page top={<TopBar title="Lock" onBack={() => router.back()} />}>
      <Sheet>
        <View>
          <ListRow
            icon="lock"
            title="Lock with fingerprint"
            second={canLock ? 'Or the way you unlock your phone. Widgets stay visible.' : 'This phone has no screen lock'}
            toggle={{
              on,
              onChange: (lock) =>
                void (lock ? ask('Lock with fingerprint', { lock, hide: true }) : ask('Turn off the lock', { lock })).catch(
                  console.warn,
                ),
              disabled: !canLock,
            }}
          />
          {on ? (
            <ListRow
              icon="snooze"
              title="Lock again"
              second="After the app has left the screen"
              value={lockTitle(settings.lockAfter)}
              onPress={() => setChoosing(true)}
            />
          ) : null}
        </View>
        {on ? (
          <View>
            <ListRow
              icon="app"
              title="Hide in recent apps"
              second={phone.hidingForbidsScreenshots() ? 'Also forbids screenshots' : undefined}
              toggle={{ on: settings.hide, onChange: (hide) => change({ hide }) }}
            />
            <ListRow
              icon="bell"
              title="Notifications on the lock screen"
              second="Set in Android"
              onPress={() => phone.openMessageSettings(null)}
            />
          </View>
        ) : null}
      </Sheet>
      <SheetOverPage visible={choosing} title="Lock again" onClose={() => setChoosing(false)}>
        {LOCK_AFTER.map((value) => (
          <OptionRow key={value} title={lockTitle(value)} chosen={value === settings.lockAfter} onPress={() => choose(value)} />
        ))}
      </SheetOverPage>
    </Page>
  );
}
