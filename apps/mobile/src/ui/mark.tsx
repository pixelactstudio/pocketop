// The marks at the start of a row: programs, systems and circles with a sign.
import { StyleSheet, View } from 'react-native';
import Svg, { Path } from 'react-native-svg';
import { markOf, SIGN_OF, type Fallback, type Kind } from '@pocketop/client/kinds.ts';

import { Icon, type IconName } from './icon.tsx';
import { Logo } from './logo.tsx';
import { logoPath, SYSTEMS } from './logos.ts';
import { radius, useTheme, type Color } from './theme.ts';

/** Signs of the design that are not logos: receivers without a free one. */
const SIGNS = new Map<string, IconName>([
  ['slack', 'number'],
  ['gotify', 'ringing'],
  ['email', 'email'],
  ['webhook', 'webhook'],
]);

/** The sign for a kind. Quieter than a logo, so that several in a row stay calm. */
const KIND_SIGN = { size: 20, color: 'textQuiet' } as const;

/** Logos that are not 22 large: 20 for one that fills its square, 24 for one that is wide or of thin lines. */
const SIZES = new Map([
  ['ffmpeg', 20],
  ['tailscale', 20],
  ['docker', 24],
  ['mariadb', 24],
  ['minio', 24],
  ['ollama', 24],
  ['openjdk', 24],
  ['php', 24],
  ['postgresql', 24],
]);

/** 40 square: the logo of what `name` is, or the sign for its kind. */
export function Mark({
  name,
  inside,
  kind,
  machine = false,
  dim = 1,
}: {
  name: string;
  /** See `markOf`. */
  inside?: string | null;
  /** What it is when nothing is known of the name. */
  kind?: Fallback;
  /** A machine that was seen near this phone. */
  machine?: boolean;
  /** Less for what does not run. */
  dim?: number;
}) {
  const theme = useTheme();
  const token = markOf(name, inside, kind);
  const sign = machine ? 'machine' : SIGNS.get(name);
  const size = SIZES.get(token) ?? 22;
  return (
    <View style={[styles.mark, { backgroundColor: theme.raised, opacity: dim }]}>
      {sign ? (
        <Icon name={sign} {...KIND_SIGN} />
      ) : token === 'pocketop' ? (
        <Logo size={24} one={theme.mark} />
      ) : token.startsWith('.') ? (
        <Icon name={SIGN_OF[token.slice(1) as Kind]} {...KIND_SIGN} />
      ) : (
        <Svg width={size} height={size} viewBox="0 0 24 24">
          <Path d={logoPath(token)} fill={theme.mark} />
        </Svg>
      )}
    </View>
  );
}

/** A circle of 40 with a sign, at the start of a row. */
export function Circle({ icon, color = 'text' }: { icon: IconName; color?: Color }) {
  const theme = useTheme();
  return (
    <View style={[styles.circle, { backgroundColor: theme.raised }]}>
      <Icon name={icon} color={color} />
    </View>
  );
}

/** Before the name of an operating system. Windows has no free logo, so it shows a laptop. */
export function SystemMark({ system, color = 'textQuiet' }: { system: string; color?: Color }) {
  const theme = useTheme();
  if (/windows/i.test(system)) return <Icon name="laptop" size={14} color={color} />;
  const found = (Object.keys(SYSTEMS) as (keyof typeof SYSTEMS)[]).find((name) =>
    system.toLowerCase().includes(name.toLowerCase()),
  );
  return (
    <Svg width={14} height={14} viewBox="0 0 24 24">
      <Path d={SYSTEMS[found ?? 'Linux']} fill={theme[color]} />
    </Svg>
  );
}

const styles = StyleSheet.create({
  mark: { width: 40, height: 40, borderRadius: radius.mark, alignItems: 'center', justifyContent: 'center' },
  circle: { width: 40, height: 40, borderRadius: 20, alignItems: 'center', justifyContent: 'center' },
});
