// What stands in front of the app while it is locked. src/lock.tsx decides when.
import { StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Button } from './button.tsx';
import { Icon } from './icon.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

export function Locked({ onUnlock }: { onUnlock: () => void }) {
  const theme = useTheme();
  const { top, bottom } = useSafeAreaInsets();
  return (
    <View style={[styles.page, { backgroundColor: theme.stage, paddingTop: top, paddingBottom: bottom + 12 }]}>
      <View style={styles.middle}>
        <View style={[styles.circle, { backgroundColor: theme.raised }]}>
          <Icon name="lock" size={32} />
        </View>
        <Text kind="title" accessibilityRole="header">
          Pocketop is locked
        </Text>
        <Text color="textQuiet">Open it the way you unlock your phone.</Text>
      </View>
      <Button label="Unlock" onPress={onUnlock} />
    </View>
  );
}

const styles = StyleSheet.create({
  page: { flex: 1, paddingHorizontal: space.margin },
  middle: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 8 },
  circle: { width: 72, height: 72, borderRadius: 36, alignItems: 'center', justifyContent: 'center', marginBottom: 16 },
});
