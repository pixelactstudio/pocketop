import { useState } from 'react';
import { Linking, Platform, StyleSheet, View } from 'react-native';

import { pageOf, percentOf, PROBLEMS } from '@/lib/update';
import { changeSettings, useSettings } from '@/settings';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { useGoBack } from '@/ui/choosing';
import { Page } from '@/ui/page';
import { FactRow, ListRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { check, INSTALLED, startUpdate, useNewer, useRefused, useUpdating } from '@/update';

import phone, { type Updating } from '../../../modules/pocketop-phone';

const API = Number(Platform.Version);

export default function Updates() {
  const back = useGoBack();
  const { updates } = useSettings();
  const newer = useNewer();
  const updating = useUpdating();
  // Also when the check was switched off meanwhile.
  const version = updating.step === 'idle' ? newer : updating.version;

  return (
    <Page top={<TopBar title="Updates" onBack={back} />}>
      <Sheet>
        <ListRow
          icon="updates"
          title="Check for updates"
          second="Each time you open the app"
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
          {version ? <Newer version={version} updating={updating} /> : updates ? <CheckNow /> : null}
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
    setSaid((await check().catch(() => true)) ? 'failed' : 'latest');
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

function Newer({ version, updating }: { version: string; updating: Updating }) {
  const refused = useRefused();
  const { step, version: tried } = updating;
  const problem = tried === version ? updating.problem : null;
  const percent = percentOf(updating);
  const says =
    step === 'downloading'
      ? 'You can leave the app meanwhile.'
      : step === 'installing'
        ? 'Android will ask in a moment.'
        : step === 'confirm'
          ? 'Android asks before it installs the update. The app closes for that. Open it again after a moment.'
          : step === 'confirmed'
            ? 'The app closes in a moment. Open it again after that.'
            : refused
              ? API < 26
                ? 'To update, allow unknown sources in the security settings.'
                : 'To update, allow Pocketop to install apps.'
              : problem
                ? PROBLEMS[problem]
                : null;
  const start = () => {
    // Android 7.0 does not know who signed the certificate of the server with the files. A browser does.
    if (API < 25) Linking.openURL(pageOf(version)).catch(console.warn);
    else startUpdate(version);
  };
  return (
    <View>
      <FactRow name="New version" value={version} />
      <FactRow name="What is new" value="GitHub" onPress={() => Linking.openURL(pageOf(version))} />
      <View style={styles.action}>
        {step === 'idle' ? (
          <Button label={problem ? 'Try again' : `Update to ${version}`} onPress={start} />
        ) : step === 'confirm' ? (
          <Button label="Install" onPress={() => void phone.confirmUpdate().catch(console.warn)} />
        ) : step === 'downloading' && percent !== null ? (
          <Button label={`Downloading ${percent}%`} share={percent / 100} onPress={start} />
        ) : (
          <Button label={WORKING[step]} working onPress={start} />
        )}
        {says ? (
          <Text
            kind="secondLine"
            color={step === 'idle' && problem && problem !== 'cancelled' ? 'critical' : 'textQuiet'}
            accessibilityLiveRegion="polite"
          >
            {says}
          </Text>
        ) : null}
      </View>
    </View>
  );
}

const WORKING = { downloading: 'Connecting to GitHub', installing: 'Preparing the installation', confirmed: 'Installing' };

const styles = StyleSheet.create({
  note: { paddingHorizontal: space.margin },
  action: { paddingHorizontal: space.margin, paddingTop: 12, gap: 8 },
});
