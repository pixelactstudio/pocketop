import { useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import { heldWords } from '@/lib/settings';
import { useSettings } from '@/settings';
import { EveryChoices, useBackground } from '@/ui/background';
import { TopBar } from '@/ui/bars';
import { Icon } from '@/ui/icon';
import { InSettings } from '@/ui/notes';
import { useNow } from '@/ui/now';
import { Page } from '@/ui/page';
import { SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useBack } from '@/ui/use-back';

import phone from '../../../modules/pocketop-phone';

export default function Widgets() {
  const router = useRouter();
  const { every, tell } = useSettings();
  const { saver, held, last } = useBackground();
  const now = useNow();
  const [allowed, setAllowed] = useState(() => phone.messages().allowed);
  useBack(() => setAllowed(phone.messages().allowed));
  const tells = tell.on && allowed;
  const why = held ? heldWords(held, every, last, now, tells) : null;
  // It delays nothing when nothing is read by itself.
  const slowed = saver && (every !== 0 || tells);

  return (
    <Page top={<TopBar title="Widgets" onBack={() => router.back()} />}>
      <Sheet>
        {why ? <InSettings {...why} onPress={() => phone.openAppSettings()} /> : null}
        <View>
          <SectionTitle title="How often they are read" />
          <EveryChoices />
          <View style={styles.lines}>
            {/* It takes the place of the line about notifications, because they are slower too. */}
            {slowed ? (
              <View style={styles.saver}>
                <Icon name="battery" color="textQuiet" />
                <Text style={styles.beside}>
                  {`Battery saver is on. Until it is off, Android lets Pocketop read less often${tells ? ', for notifications too' : ''}.`}
                </Text>
              </View>
            ) : null}
            <Text kind="secondLine" color="textQuiet" style={styles.line}>
              {every === 0
                ? 'The sign at the top right of a widget still reads at once. The time beside it says how old the values are.'
                : 'All widgets are read together. 15 minutes is the shortest time that Android allows, and it can take longer to save battery.'}
            </Text>
            {tells && !slowed ? (
              <Text kind="secondLine" color="textQuiet" style={styles.line}>
                Notifications do not get slower: the phone still looks for new alerts every 15 minutes.
              </Text>
            ) : null}
          </View>
        </View>
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({
  lines: { paddingTop: 8, gap: 12 },
  saver: { flexDirection: 'row', gap: 10, paddingHorizontal: space.margin },
  beside: { flex: 1 },
  line: { paddingHorizontal: space.margin },
});
