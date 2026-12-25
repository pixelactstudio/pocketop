import Svg, { Circle, Path } from 'react-native-svg';

import { useTheme, type Color } from './theme.ts';

/**
 * At the circle of a machine on which a rule fires. Warning is small and plain, critical is larger
 * and has a mark, so the two differ without their colour. Full: new. Hollow: seen, still fires.
 * The label of the machine says it to TalkBack.
 */
export function AlertDot({
  severity,
  seen = false,
  ground = 'sheet',
}: {
  severity: 'warning' | 'critical';
  seen?: boolean;
  /** The colour around the dot, the one of what it lies on. */
  ground?: Color;
}) {
  const theme = useTheme();
  const critical = severity === 'critical';
  const color = theme[critical ? 'critical' : 'warningFill'];
  const mark = seen ? color : theme.onBadgeCritical;
  return (
    <Svg width={20} height={20} viewBox="0 0 20 20">
      <Circle cx={10} cy={10} r={critical ? 10 : 8} fill={theme[ground]} />
      <Circle
        cx={10}
        cy={10}
        r={seen ? (critical ? 6 : 4) : critical ? 7 : 5}
        fill={seen ? 'none' : color}
        stroke={seen ? color : 'none'}
        strokeWidth={2}
      />
      {critical ? (
        <>
          <Path d="M10 6.9V10.4" stroke={mark} strokeWidth={1.8} strokeLinecap="round" />
          <Circle cx={10} cy={13} r={1} fill={mark} />
        </>
      ) : null}
    </Svg>
  );
}
