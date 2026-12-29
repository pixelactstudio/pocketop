import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import { cleanText } from '@pocketop/client/check.ts';
import { when } from '@pocketop/client/format.ts';
import { saidOf } from '@pocketop/client/said.ts';

import { bringBack, idOf, ignoredNow } from '@/lib/notifications';
import { useMachines } from '@/machines';
import { changeNotifications, useNotifications } from '@/notifications';
import { TopBar } from '@/ui/bars';
import { IgnoredRow } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { Page } from '@/ui/page';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

export default function Ignored() {
  const router = useRouter();
  const entries = useMachines();
  const now = useNow();
  const ignored = ignoredNow(useNotifications(), now);
  const names = new Map(entries.map(({ machine }) => [machine.fingerprint, machine.name]));
  return (
    <Page top={<TopBar title="Ignored" onBack={() => router.back()} />}>
      <Sheet>
        <View>
          {ignored.map((one) => (
            <IgnoredRow
              key={idOf(one)}
              title={saidOf(cleanText(one.message, 200)).line}
              machine={names.get(one.machine) ?? ''}
              until={
                one.until === 'always'
                  ? 'always'
                  : one.until === 'change'
                    ? 'until it changes'
                    : `until ${when(one.until, now)}`
              }
              onBringBack={() => changeNotifications((state) => bringBack(state, one))}
            />
          ))}
          <Text kind="secondLine" color="textQuiet" style={styles.note}>
            {ignored.length === 0
              ? 'Nothing is ignored.'
              : 'They still stand on their machine under Alerts, and receivers still get their messages.'}
          </Text>
        </View>
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({ note: { paddingHorizontal: space.margin, paddingTop: 4 } });
