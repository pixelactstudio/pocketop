// The one line of the first screen about updates: that there is one, how far it is and what became of it.
import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';

import { newsPage } from '../lib/news.ts';
import { useUpdateLine } from '../update.ts';
import { IconButton } from './button.tsx';
import { Arrow } from './icon.tsx';
import { RowFrame } from './rows.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';

export function UpdateLine() {
  const router = useRouter();
  const line = useUpdateLine();
  if (!line) return null;
  const { text, isUpdated, close } = line;
  const open = () => {
    if (isUpdated) close?.();
    router.push(isUpdated ? newsPage() : '/settings/update');
  };
  return (
    <View style={styles.line}>
      <RowFrame label={text} onPress={open} style={styles.words}>
        <Text color="textQuiet" style={styles.shrink}>
          {text}
        </Text>
        <Arrow size={16} color="textQuiet" />
      </RowFrame>
      {close ? <IconButton icon="close" label={`Hide “${text}”`} onPress={close} /> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  line: { flexDirection: 'row', alignItems: 'center', paddingRight: space.margin, paddingBottom: 4 },
  words: { flex: 1, minHeight: 48, gap: 6, paddingHorizontal: space.margin },
  shrink: { flexShrink: 1 },
});
