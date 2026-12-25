import { Text as NativeText, type TextProps } from 'react-native';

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

export function Text({
  kind = 'text',
  color = 'text',
  style,
  ...props
}: TextProps & { kind?: keyof typeof type; color?: Color }) {
  const theme = useTheme();
  return (
    <NativeText
      maxFontSizeMultiplier={MOST[kind]}
      {...props}
      style={[type[kind], { color: theme[color] }, style]}
    />
  );
}
