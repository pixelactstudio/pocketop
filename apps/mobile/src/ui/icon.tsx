import { memo, useEffect } from 'react';
import { View } from 'react-native';
import Animated, { cancelAnimation, Easing, useAnimatedStyle, useSharedValue, withRepeat, withTiming } from 'react-native-reanimated';
import Svg, { Path } from 'react-native-svg';

import { ICONS, type IconName } from './icons.ts';
import { useReducedMotion } from './motion.ts';
import { useTheme, type Color } from './theme.ts';

export type { IconName };

/** A sign for the eye only. What it means stands in the label of its row or button. */
export function Icon({ name, size = 20, color = 'text' }: { name: IconName; size?: number; color?: Color }) {
  const theme = useTheme();
  // The line on the screen, as the design draws it for each size.
  const line = size >= 24 ? 1.8 : size >= 18 ? 1.6 : 1.5;
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={theme[color]}
      strokeWidth={(line * 24) / size}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <Path d={ICONS[name]} />
    </Svg>
  );
}

/**
 * The chevron at the end of a row. It takes less room than its sign. Kept, because a row makes a new
 * one with each value.
 */
export const Arrow = memo(function Arrow({
  name = 'next',
  color = 'chevron',
  size = 20,
}: {
  name?: IconName;
  color?: Color;
  size?: 14 | 16 | 20;
}) {
  return (
    <View style={{ width: size === 20 ? 10 : size / 2, height: size, justifyContent: 'center' }}>
      <View style={{ position: 'absolute', left: size === 20 ? -4 : -size * 0.18 }}>
        <Icon name={name} size={size} color={color} />
      </View>
    </View>
  );
});

/** Turns while the machine works. */
export function Spinner({ size = 20, color = 'text' }: { size?: number; color?: Color }) {
  const still = useReducedMotion();
  const turn = useSharedValue(0);
  useEffect(() => {
    if (still) return;
    turn.set(withRepeat(withTiming(360, { duration: 1000, easing: Easing.linear }), -1));
    return () => cancelAnimation(turn);
  }, [still, turn]);
  const style = useAnimatedStyle(() => ({ transform: [{ rotate: `${turn.get()}deg` }] }));
  return (
    <Animated.View style={[{ width: size, height: size }, style]}>
      <Icon name="working" size={size} color={color} />
    </Animated.View>
  );
}
