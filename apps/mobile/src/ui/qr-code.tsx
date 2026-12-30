// The QR code of a link, dark on white in either theme, so that any camera reads it.
import { View, StyleSheet } from 'react-native';
import Svg, { Path, Rect } from 'react-native-svg';
import { qr } from '@pocketop/client/qr.ts';

/** The light modules that a code needs around it. */
const MARGIN = 4;

/** Nothing for a text that is longer than a code holds. */
export function QrCode({ text }: { text: string }) {
  const rows = qr(text);
  if (!rows) return null;
  const side = rows.length + 2 * MARGIN;
  // Each run of dark modules as one piece, so that no hairlines show between them.
  const path = rows
    .flatMap((row, y) =>
      [...row.map(Number).join('').matchAll(/1+/g)].map(
        ({ 0: run, index }) => `M${index + MARGIN} ${y + MARGIN}h${run.length}v1h-${run.length}z`,
      ),
    )
    .join('');
  return (
    <View accessible accessibilityLabel="QR code of the link" style={styles.code}>
      <Svg width="100%" height="100%" viewBox={`0 0 ${side} ${side}`}>
        <Rect width={side} height={side} fill="#ffffff" />
        <Path d={path} fill="#000000" />
      </Svg>
    </View>
  );
}

const styles = StyleSheet.create({ code: { width: '100%', maxWidth: 320, aspectRatio: 1, alignSelf: 'center' } });
