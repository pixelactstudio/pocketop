import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Share, StyleSheet, View } from 'react-native';

import { copy } from '@/copy';
import { TopBar } from '@/ui/bars';
import { Button, Segments } from '@/ui/button';
import { Command } from '@/ui/first-run';
import { Page, UPDATE, useSay } from '@/ui/page';
import { SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

/** The same command installs and updates. */
const INSTALL = { Linux: UPDATE.unix, Windows: UPDATE.windows, macOS: UPDATE.unix };

export default function Add() {
  const router = useRouter();
  return (
    <Page top={<TopBar title="Add a machine" onBack={() => router.back()} />}>
      <Sheet>
        <Ways />
        <Install />
      </Sheet>
    </Page>
  );
}

function Ways() {
  const router = useRouter();
  const say = useSay();
  return (
    <View>
      <SectionTitle title="On the machine, run" />
      <View style={styles.inset}>
        <Command command="pocketop pair" onCopy={() => copy('pocketop pair').then(() => say({ text: 'Copied' }))} />
        <Text kind="paragraph" color="textQuiet" style={styles.text}>
          It shows a QR code and a link. Both work once, for five minutes.
        </Text>
        <Button icon="scan" label="Scan the QR code" onPress={() => router.push('/pair')} />
        <Button
          kind="quiet"
          icon="paste"
          label="Paste the link"
          onPress={() => router.push({ pathname: '/pair', params: { mode: 'paste' } })}
        />
      </View>
    </View>
  );
}

function Install() {
  const say = useSay();
  const [system, setSystem] = useState<keyof typeof INSTALL>('Linux');
  const command = INSTALL[system];
  return (
    <View>
      <SectionTitle title="Not installed yet?" />
      <View style={styles.inset}>
        <Segments label="System" options={['Linux', 'Windows', 'macOS']} value={system} onChange={setSystem} />
        <Command command={command} onCopy={() => copy(command).then(() => say({ text: 'Copied' }))} />
        <Button kind="quiet" icon="share" label="Send it to the computer" onPress={() => Share.share({ message: command })} />
        <Text kind="paragraph" color="textQuiet">
          It downloads the latest release, compares its checksum and installs it. Then run pocketop pair. If remote
          access is off, it tells you what to put into the config.
        </Text>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  inset: { paddingHorizontal: space.margin, gap: 8 },
  text: { paddingVertical: 4 },
});
