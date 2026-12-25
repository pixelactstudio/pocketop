import { useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import type { Channel } from '@/lib/messages';
import { everyWords, type Tell } from '@/lib/settings';
import { changeSettings, useSettings } from '@/settings';
import { EveryRow, HeldBack } from '@/ui/background';
import { TopBar } from '@/ui/bars';
import { Page } from '@/ui/page';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useBack } from '@/ui/use-back';

import phone from '../../../modules/pocketop-phone';

const OFF_IN_ANDROID = 'Turned off in the settings of Android';

export default function TellMe() {
  const router = useRouter();
  const { tell, every } = useSettings();
  const change = (parts: Partial<Tell>) => changeSettings({ tell: { ...tell, ...parts } });
  const [android, setAndroid] = useState(() => phone.messages());
  const look = () => setAndroid(phone.messages());
  useBack(look);
  const on = tell.on && android.allowed;

  const turn = async (on: boolean) => {
    // Android asks once. After that, only its own settings can allow it.
    if (on && !android.allowed) {
      if (!android.canAsk) return phone.openMessageSettings(null);
      const isAllowed = await phone.askForMessages();
      look();
      if (!isAllowed) return;
    }
    change({ on });
  };
  /** One kind can be turned off in Android too. The switch then leads there. */
  const row = (part: keyof Tell, channel: Channel | null) => {
    const isOff = on && channel !== null && android.blocked.includes(channel);
    return {
      second: isOff ? OFF_IN_ANDROID : undefined,
      toggle: {
        on: tell[part] && !isOff,
        onChange: (on: boolean) => (isOff ? phone.openMessageSettings(channel) : change({ [part]: on })),
        disabled: !on,
      },
    };
  };
  return (
    <Page top={<TopBar title="Notifications" onBack={() => router.back()} />}>
      <Sheet>
        <ListRow
          icon="bell"
          title="Tell me on this phone"
          second={android.allowed || android.canAsk ? (every === 0 ? 'Only while the app is open' : 'Also while the app is closed') : OFF_IN_ANDROID}
          toggle={{ on, onChange: turn }}
        />
        <View>
          <SectionTitle title="What it tells" />
          {/* They keep what was chosen while the first switch is off. */}
          <View style={!on && styles.quiet}>
            <ListRow icon="critical" iconColor="critical" title="Critical alerts" {...row('critical', 'critical')} />
            <ListRow icon="warning" iconColor="warning" title="Warnings" {...row('warnings', 'warning')} />
            <ListRow
              icon="service"
              title="Failed services"
              {...row('services', null)}
              second="By the rule that comes with Pocketop"
            />
            <ListRow icon="fine" title="When an alert has ended" {...row('ended', 'ended')} />
          </View>
        </View>
        <View>
          <EveryRow />
          <HeldBack />
        </View>
        <View style={styles.notes}>
          <Text kind="paragraph" color="textQuiet">
            {every === 0
              ? 'The phone reads nothing while the app is closed. You see alerts when you open it.'
              : `The phone reads your machines every ${everyWords(every).every} in the background, so an alert arrives up to ${everyWords(every).upTo} late, and only from a machine that the phone can reach. While the phone lies still with its screen off, Android can make it later.`}
          </Text>
          <Text kind="secondLine" color="textQuiet">
            A receiver is faster: the machine sends its messages itself, at once. You find it under Alerts of a
            machine.
          </Text>
        </View>
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({
  quiet: { opacity: 0.4 },
  notes: { paddingHorizontal: space.margin, gap: 12 },
});
