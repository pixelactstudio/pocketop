import { CameraView, useCameraPermissions } from 'expo-camera';
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { Linking, ScrollView, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { parsePairingLink, type PairingLink } from '@/lib/link';
import { add, paired } from '@/machines';
import { Button, Card, Fact, Field, Icon, Notice, styles as shared, Text } from '@/ui/kit';
import { useColors } from '@/ui/theme';

export default function Pair() {
  // Another link can be opened while this screen is there.
  const { link } = useLocalSearchParams<{ link?: string }>();
  return <Steps key={link} opened={link ?? null} />;
}

function Steps({ opened }: { opened: string | null }) {
  const first = opened === null ? null : parsePairingLink(opened);
  const [link, setLink] = useState<PairingLink | null>(typeof first === 'object' ? first : null);
  const [problem, setProblem] = useState<string | null>(typeof first === 'string' ? first : null);

  const read = (text: string) => {
    const result = parsePairingLink(text);
    setLink(typeof result === 'object' ? result : null);
    setProblem(typeof result === 'string' ? result : null);
    return typeof result === 'object';
  };
  if (link) return <Confirm link={link} onCancel={() => setLink(null)} />;
  return <Enter problem={problem} onText={read} />;
}

function Enter({ problem, onText }: { problem: string | null; onText: (text: string) => boolean }) {
  const [text, setText] = useState('');
  const [scanning, setScanning] = useState(false);
  const [permission, requestPermission] = useCameraPermissions();
  const insets = useSafeAreaInsets();
  const refused = permission !== null && !permission.granted && !permission.canAskAgain;

  const scan = async () => {
    if (refused) return Linking.openSettings();
    if (permission?.granted || (await requestPermission()).granted) setScanning(true);
  };

  if (scanning && permission?.granted) {
    return (
      <View style={[shared.grow, { paddingBottom: insets.bottom + 16 }]}>
        <CameraView
          accessibilityLabel="Camera. Point it at the QR code."
          barcodeScannerSettings={{ barcodeTypes: ['qr'] }}
          onBarcodeScanned={({ data }) => {
            onText(data);
            setScanning(false);
          }}
          style={shared.grow}
        />
        <View style={shared.content}>
          <Text style={shared.center}>Point the camera at the QR code in the terminal.</Text>
          <Button label="Cancel" onPress={() => setScanning(false)} />
        </View>
      </View>
    );
  }

  return (
    <ScrollView
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={[shared.content, styles.steps, { paddingBottom: insets.bottom + 16 }]}
    >
      {problem ? <Problem text={problem} /> : null}
      <Text>
        On the machine, run <Text strong>pocketop pair</Text>. It shows a QR code and a link. Both work once, for
        five minutes.
      </Text>
      <Button
        kind="filled"
        icon="qr_code_scanner"
        label={refused ? 'Allow the camera in the settings' : 'Scan the QR code'}
        onPress={scan}
      />
      {refused ? (
        <Text size="small" color="muted">
          Scanning needs the camera. You can also paste the link below.
        </Text>
      ) : null}
      <Field
        label="Or paste the link"
        value={text}
        onChangeText={setText}
        placeholder="pocketop://pair?…"
        autoCapitalize="none"
        autoComplete="off"
        importantForAutofill="no"
        inputMode="url"
        onSubmitEditing={() => onText(text)}
      />
      <Button label="Continue" onPress={() => onText(text)} />
    </ScrollView>
  );
}

/** A link can come from anywhere, so nothing connects before the user has agreed. */
function Confirm({ link, onCancel }: { link: PairingLink; onCancel: () => void }) {
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const known = paired(link);

  const pair = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await add(link);
      router.replace({ pathname: '/machine/[id]', params: { id: link.fingerprint } });
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error));
      setBusy(false);
    }
  };

  return (
    <ScrollView contentContainerStyle={[shared.content, styles.steps, { paddingBottom: insets.bottom + 16 }]}>
      <Notice
        icon="computer"
        title={`Pair with ${link.name}?`}
        text="Go on only if you just ran “pocketop pair” on this machine yourself."
      />
      <Card>
        <Fact name="Machine" value={link.name} />
        <Fact name={link.hosts.length > 1 ? 'Addresses' : 'Address'} value={link.hosts.join('\n')} />
        <Fact name="Certificate" value={link.fingerprint.slice(0, 16)} />
      </Card>
      {known ? (
        <Text color="muted">
          This machine is already here as {known.machine.name}. Pairing again replaces the old pairing and keeps
          its name and tags.
        </Text>
      ) : null}
      {problem ? <Problem text={problem} /> : null}
      <Button kind="filled" label={busy ? 'Pairing…' : 'Pair'} busy={busy} onPress={pair} />
      {busy ? null : <Button label="Cancel" onPress={onCancel} />}
    </ScrollView>
  );
}

function Problem({ text }: { text: string }) {
  const colors = useColors();
  return (
    <View style={shared.row} accessibilityLiveRegion="assertive">
      <Icon name="error" color={colors.critical} />
      <Text style={shared.grow}>{text}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  steps: { gap: 16 },
});
