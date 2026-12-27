// The one line of the first screen while a newer version is known.
import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';

import { dismiss, useNewer } from '../update.ts';
import { IconButton } from './button.tsx';
import { Arrow } from './icon.tsx';
import { RowFrame } from './rows.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';

export function UpdateLine() {
  const router = useRouter();
  const { version, line } = useNewer();
  if (!version || !line) return null;
  const text = `Version ${version} is out`;
  return (
    <View style={styles.line}>
      <RowFrame label={text} onPress={() => router.push('/settings/update')} style={styles.words}>
        <Text color="textQuiet" style={styles.shrink}>
          {text}
        </Text>
        <Arrow size={16} color="textQuiet" />
      </RowFrame>
      <IconButton icon="close" label={`Hide until the version after ${version}`} onPress={() => dismiss(version)} />
    </View>
  );
}

const styles = StyleSheet.create({
  line: { flexDirection: 'row', alignItems: 'center', paddingRight: space.margin, paddingBottom: 4 },
  words: { flex: 1, minHeight: 48, gap: 6, paddingHorizontal: space.margin },
  shrink: { flexShrink: 1 },
});
