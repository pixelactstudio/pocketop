// The marks at the start of a row: programs, systems and circles with a sign.
import { StyleSheet, View } from 'react-native';
import Svg, { Path } from 'react-native-svg';

import { Icon, type IconName } from './icon.tsx';
import { Logo } from './logo.tsx';
import { PROGRAMS, SYSTEMS } from './logos.ts';
import { Text } from './text.tsx';
import { radius, useTheme, type Color } from './theme.ts';

/** Signs of the design that are not logos: receivers without a free one. */
const SIGNS: Record<string, IconName> = {
  slack: 'number',
  gotify: 'ringing',
  email: 'email',
  webhook: 'webhook',
};

/** Names under which a program with a logo also runs. */
const ALSO: Record<string, string> = {
  postgresql: 'postgres',
  docker: 'dockerd',
  mariadb: 'mariadbd',
  'redis-server': 'redis',
  tailscaled: 'tailscale',
  'pihole-FTL': 'pihole',
  'gnome-shell': 'gnome',
  nodejs: 'node',
};

/** 40 square. A program without a logo shows its first letter. */
export function Mark({
  name,
  service = false,
  machine = false,
  dim = 1,
}: {
  name: string;
  /** A service of the system without a logo shows the sign for services. */
  service?: boolean;
  /** A machine that was seen near this phone. */
  machine?: boolean;
  /** Less for what does not run. */
  dim?: number;
}) {
  const theme = useTheme();
  const program = PROGRAMS[name] ?? PROGRAMS[ALSO[name] ?? (name.startsWith('php-fpm') ? 'php-fpm' : '')];
  const sign = machine ? 'machine' : (SIGNS[name] ?? (!program && service ? 'service' : undefined));
  return (
    <View style={[styles.mark, { backgroundColor: theme.raised, opacity: dim }]}>
      {name === 'pocketop' ? (
        <Logo size={24} one={theme.mark} />
      ) : sign ? (
        <Icon name={sign} color="mark" />
      ) : program ? (
        <Svg width={program.size} height={program.size} viewBox="0 0 24 24">
          <Path d={program.d} fill={theme.mark} />
        </Svg>
      ) : (
        <Text kind="rowValue" color="mark" maxFontSizeMultiplier={1.3}>
          {name.slice(0, 1).toUpperCase()}
        </Text>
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
