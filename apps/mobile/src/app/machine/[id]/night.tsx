// The night watch: one machine on a black screen that stays on, to be read from across the room.
// Opened by holding "Live". Nothing on it flashes or moves by itself.
import { Stack } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { useEffect, useState } from 'react';
import { StyleSheet, useWindowDimensions, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { cleanText } from '@pocketop/client/check.ts';
import { clock, share } from '@pocketop/client/format.ts';
import { curve } from '@pocketop/client/live.ts';
import { saidOf } from '@pocketop/client/said.ts';

import { firingOn } from '@/lib/notifications';
import { useMachineState } from '@/machines';
import { useNotifications } from '@/notifications';
import { useAwake } from '@/ui/awake';
import { NightGraph } from '@/ui/graphs/night';
import { Icon } from '@/ui/icon';
import { useAnswer, useEntry } from '@/ui/machine';
import { SIGNS } from '@/ui/rows';
import { Text } from '@/ui/text';
import { ThemeSetting, type Color } from '@/ui/theme';
import { usePresent } from '@/ui/use-live';

const NEEDS = { cpu: true };
const MINUTE = 60_000;

export default function Night() {
  useAwake(true, true);
  return (
    <ThemeSetting value="dark">
      <Stack.Screen options={{ animation: 'fade', contentStyle: styles.black }} />
      <StatusBar hidden style="light" />
      <Watch />
    </ThemeSetting>
  );
}

const thisMinute = () => Math.floor(Date.now() / MINUTE) * MINUTE;

/** A clock on a wall has to change with the minute, which `useNow` may see half a minute late. */
function useMinute() {
  const [minute, setMinute] = useState(thisMinute);
  useEffect(() => {
    const timer = setInterval(() => setMinute(thisMinute), 1000);
    return () => clearInterval(timer);
  }, []);
  return minute;
}

function Watch() {
  const { machine, connection } = useEntry();
  const { status, live, recent, ahead, edits } = useMachineState(connection, NEEDS);
  const now = useMinute();
  const [alert] = firingOn(useNotifications(), machine.fingerprint, now);
  const { width, height } = useWindowDimensions();
  const { top } = useSafeAreaInsets();
  const old = status !== 'online';
  const rules = useAnswer(alert ? `rules ${edits}` : null, !old, () => connection.rules());
  // With the value of now, as it stands below another one.
  const [said] = usePresent(connection, rules.data, alert ? [alert] : []);
  const values = curve(recent, 'cpu', ({ cpu }) => cpu?.usage);
  const last = values.at(-1)?.value;
  const wide = width > height;

  const line = (message: string) => saidOf(cleanText(message, 200)).line;
  const says: { text: string; spoken?: string; icon?: 'offline' | 'warning' | 'critical'; color: Color } = old
    ? live.time > 0
      ? { text: `Connection lost at ${clock(live.time - (ahead ?? 0))}`, icon: 'offline', color: 'textQuiet' }
      : { text: 'Not connected', icon: 'offline', color: 'textQuiet' }
    : alert && alert.severity !== 'info'
      ? {
          text: line((said ?? alert).message),
          // The value of now changes each second, and a screen reader would read out each change.
          spoken: line(alert.message),
          icon: alert.severity,
          color: SIGNS[alert.severity].color,
        }
      : { text: 'CPU', color: 'textQuiet' };
  // What stands at one place all night burns into some screens, so it goes a little each minute.
  const step = (now / MINUTE) % 8;
  const moved = { transform: [{ translateX: (step < 4 ? step : 8 - step) * 3 }, { translateY: step * 2 }] };
  return (
    <View style={[styles.fill, styles.black]}>
      <View style={styles.graph}>
        <NightGraph values={values} width={width} height={Math.round(height * (wide ? 0.42 : 0.46))} old={old} />
      </View>
      <View style={[styles.words, { paddingTop: wide ? 28 : Math.max(top, 28) + 40 }, moved]}>
        <View style={styles.head}>
          <Text kind="section" color="textQuiet" numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
            {machine.name}
          </Text>
          <Text kind="section" color="textQuiet">
            {clock(now)}
          </Text>
        </View>
        <Text
          kind="number"
          color={old ? 'textQuiet' : 'text'}
          numberOfLines={1}
          adjustsFontSizeToFit
          allowFontScaling={false}
          style={[styles.number, wide ? styles.numberWide : styles.numberTall]}
        >
          {last === undefined ? '–' : share(last)}
        </Text>
        <View accessible accessibilityLabel={says.spoken ?? says.text} accessibilityLiveRegion="polite" style={styles.says}>
          {says.icon ? <Icon name={says.icon} size={20} color={says.color} /> : null}
          <Text kind="paragraph" color={says.color} numberOfLines={2} style={styles.shrink}>
            {says.text}
          </Text>
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  black: { backgroundColor: '#000000' },
  graph: { position: 'absolute', left: 0, right: 0, bottom: 0 },
  words: { paddingHorizontal: 24 },
  head: { flexDirection: 'row', justifyContent: 'space-between', gap: 24 },
  shrink: { flexShrink: 1 },
  number: { opacity: 0.68 },
  numberTall: { fontSize: 144, lineHeight: 160, letterSpacing: -7, marginTop: 32 },
  numberWide: { fontSize: 120, lineHeight: 132, letterSpacing: -6, marginTop: 4 },
  says: { flexDirection: 'row', alignItems: 'center', gap: 8, marginTop: 6 },
});
