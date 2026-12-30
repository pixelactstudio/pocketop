import { Text as NativeText, type TextProps } from 'react-native';

import { useRoom } from './panes.ts';
import { type, useTheme, type Color } from './theme.ts';

/** Large type keeps its place better when it grows less than small type. */
const MOST: Partial<Record<keyof typeof type, number>> = {
  number: 1.3,
  welcome: 1.4,
  title: 1.5,
  figure: 1.5,
  circle: 1.15,
  circleSmall: 1.15,
};

/**
 * Android does not let a text that was shrunk to fit grow again, as after the phone is folded. So a new
 * width starts it anew.
 */
function Fitted(props: TextProps) {
  return <NativeText key={useRoom()} {...props} />;
}

export function Text({
  kind = 'text',
  color = 'text',
  style,
  ...props
}: TextProps & { kind?: keyof typeof type; color?: Color }) {
  const theme = useTheme();
  const Shown = props.adjustsFontSizeToFit ? Fitted : NativeText;
  return (
    <Shown
      maxFontSizeMultiplier={MOST[kind]}
      {...props}
      style={[type[kind], { color: theme[color] }, style]}
    />
  );
}
