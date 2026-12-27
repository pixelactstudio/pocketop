import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { Linking, Platform, StyleSheet, View } from 'react-native';

import { PROBLEMS, RELEASES } from '@/lib/update';
import { changeSettings, useSettings } from '@/settings';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { Page } from '@/ui/page';
import { FactRow, ListRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useBack } from '@/ui/use-back';
import { check, INSTALLED, useNewer } from '@/update';

import phone from '../../../modules/pocketop-phone';

const API = Number(Platform.Version);

export default function Updates() {
  const router = useRouter();
  const { updates } = useSettings();
  const { version } = useNewer();

  return (
    <Page top={<TopBar title="Updates" onBack={() => router.back()} />}>
      <Sheet>
        <ListRow
          icon="updates"
          title="Check for updates"
          second="Once a day, when the app is open"
          toggle={{
            on: updates,
            onChange: (on) => {
              changeSettings({ updates: on });
              if (on) check().catch(console.warn);
            },
          }}
        />
        <View>
          <FactRow name="Installed" value={INSTALLED} />
          {version ? <Newer version={version} /> : updates ? <CheckNow /> : null}
        </View>
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          The check asks github.com for the number of the latest version. It sends nothing about you, this phone or your
          machines. Android asks before it installs anything.
        </Text>
      </Sheet>
    </Page>
  );
}

function CheckNow() {
  const [said, setSaid] = useState<'checking' | 'latest' | 'failed' | null>(null);
  const now = async () => {
    setSaid('checking');
    setSaid((await check(true).catch(() => true)) ? 'failed' : 'latest');
  };
  return (
    <View style={styles.action}>
      <Button kind="quiet" label="Check now" working={said === 'checking'} onPress={() => void now()} />
      {said === 'latest' || said === 'failed' ? (
        <Text kind="secondLine" color="textQuiet" accessibilityLiveRegion="polite">
          {said === 'latest' ? 'No newer version was found.' : 'The check did not work. Try again later.'}
        </Text>
      ) : null}
    </View>
  );
}

/** The update itself goes on in Kotlin when this page is left. */
function Newer({ version }: { version: string }) {
  const [updating, setUpdating] = useState(() => phone.updating());
  /** The settings of Android were opened, to allow the installation. */
  const [allowing, setAllowing] = useState(false);
  const [refused, setRefused] = useState(false);

  useEffect(() => {
    const look = () => setUpdating(phone.updating());
    const subscription = phone.addListener('onUpdate', look);
    look();
    return () => subscription.remove();
  }, []);
  useBack(() => {
    setUpdating(phone.updating());
    if (!allowing) return;
    setAllowing(false);
    if (phone.canInstall()) phone.update(version);
    else setRefused(true);
  });

  const start = () => {
    // Android 7.0 does not know who signed the certificate of the server with the files. A browser does.
    if (API < 25) return void Linking.openURL(`${RELEASES}/tag/v${version}`).catch(console.warn);
    setRefused(false);
    if (phone.canInstall()) return phone.update(version);
    setAllowing(true);
    phone.openInstallSettings();
  };
  const { step, percent, problem } = updating;
  const says = refused
    ? API < 26
      ? 'To update, allow unknown sources in the security settings.'
      : 'To update, allow Pocketop to install apps.'
    : step === 'confirm'
      ? 'Android asks before it installs it. Tap Install if you do not see its question.'
      : problem
        ? PROBLEMS[problem]
        : null;

  return (
    <View>
      <FactRow name="New version" value={version} />
      <FactRow name="What is new" value="GitHub" onPress={() => Linking.openURL(`${RELEASES}/tag/v${version}`)} />
      <View style={styles.action}>
        {step === 'confirm' ? (
          <Button label="Install" onPress={() => void phone.confirmUpdate().catch(console.warn)} />
        ) : (
          <Button
            label={
              step === 'downloading' ? `Downloading, ${percent}%` : step === 'installing' ? 'Installing' : `Update to ${version}`
            }
            working={step !== 'idle'}
            onPress={start}
          />
        )}
        {says ? (
          <Text kind="secondLine" color="textQuiet" accessibilityLiveRegion="polite">
            {says}
          </Text>
        ) : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  note: { paddingHorizontal: space.margin },
  action: { paddingHorizontal: space.margin, paddingTop: 12, gap: 8 },
});
