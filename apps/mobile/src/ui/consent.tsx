// The question about usage data and crash reports, or where nobody has to be asked, the notice.
import collected from '@pocketop/telemetry/collected.json' with { type: 'json' };
import { usePathname, useRouter, useSegments } from 'expo-router';
import { useEffect, useState } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';

import { choose, screenName, sheetFor } from '../lib/telemetry.ts';
import { useMachines } from '../machines.ts';
import { changeConsent, screenShown, useConsent } from '../telemetry.ts';
import { Button } from './button.tsx';
import { SheetOverPage } from './sheet.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';

/** Stands below the pages, so that it also counts which of them are shown. */
export function Consent() {
  const router = useRouter();
  const pathname = usePathname();
  const name = screenName(useSegments());
  const consent = useConsent();
  const machines = useMachines();
  const [later, setLater] = useState(false);
  useEffect(() => screenShown(name), [pathname, name]);

  const sheet = sheetFor(consent);
  // Stays what it was while the sheet leaves.
  const [last, setLast] = useState(sheet);
  if (sheet && sheet !== last) setLast(sheet);
  // On the list of machines, where it is in nobody's way. The question has time until there is one, but
  // the notice has not, because something is sent already.
  const isTime = sheet === 'notice' || machines.length > 0;
  const visible = !__DEV__ && sheet !== null && !later && isTime && pathname === '/';
  const isQuestion = last === 'question';

  const turn = (on: boolean) => changeConsent((before) => choose(before, { usage: on, crashes: on }));
  const seen = () => changeConsent((before) => ({ ...before, told: true }));

  return (
    <SheetOverPage
      visible={visible}
      title="Usage data and crash reports"
      onClose={isQuestion ? () => setLater(true) : seen}
    >
      <View style={styles.all}>
        <Text kind="rowName">{isQuestion ? collected.question : collected.notice}</Text>
        <Text kind="paragraph" color="textQuiet">
          {`${collected.why} ${collected.safe}`}
        </Text>
        <Pressable accessibilityRole="link" onPress={() => router.push('/settings/usage')} style={styles.link}>
          <Text kind="textMedium" color="accent">
            What is collected
          </Text>
        </Pressable>
        {/* Both answers look the same. */}
        <View style={styles.buttons}>
          <Button kind="quiet" label={isQuestion ? 'Allow' : 'OK'} onPress={isQuestion ? () => turn(true) : seen} />
          <Button kind="quiet" label={isQuestion ? 'No thanks' : 'Turn off'} onPress={() => turn(false)} />
        </View>
      </View>
    </SheetOverPage>
  );
}

const styles = StyleSheet.create({
  all: { paddingHorizontal: space.margin, gap: 12 },
  link: { minHeight: 48, justifyContent: 'center' },
  buttons: { gap: 8 },
});
