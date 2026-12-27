// The first run: three pictures of the app above a sheet whose words change with them.
import { useRouter } from 'expo-router';
import { useState, type ReactNode } from 'react';
import { StyleSheet, useWindowDimensions, View } from 'react-native';
import Animated, {
  useAnimatedReaction,
  useAnimatedScrollHandler,
  useSharedValue,
} from 'react-native-reanimated';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { scheduleOnRN } from 'react-native-worklets';

import { changeSettings } from '@/settings';
import { LiveMark } from '@/ui/bars';
import { Button, Chips } from '@/ui/button';
import { PageDots } from '@/ui/first-run';
import { Lanes } from '@/ui/graphs/lanes';
import { LiveGraph } from '@/ui/graphs/live';
import { Spark } from '@/ui/graphs/spark';
import { MachineRowSmall } from '@/ui/machine-row';
import { ProcessRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Headline, Legend } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space, useTheme } from '@/ui/theme';

const WORDS = [
  ['See what your computers do.', 'Live, with the programs behind it.'],
  ['And what they did at 03:12.', 'Every machine keeps a year of its own.'],
  ['Nothing in between.', 'No account and no server in between. The code is open source, so you can check.'],
] as const;

export default function Welcome() {
  const router = useRouter();
  const theme = useTheme();
  const { top, bottom } = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const [at, setAt] = useState(0);
  /** Between two pages while a finger moves. */
  const page = useSharedValue(0);
  const scroll = useAnimatedScrollHandler((event) => {
    page.set(event.contentOffset.x / event.layoutMeasurement.width);
  });
  useAnimatedReaction(
    () => Math.round(page.value),
    (now, before) => {
      if (now !== before) scheduleOnRN(setAt, Math.min(2, Math.max(0, now)));
    },
  );

  const add = () => {
    changeSettings({ welcomed: true });
    router.replace('/');
    router.push('/add');
  };

  return (
    <View style={[styles.fill, { backgroundColor: theme.stage, paddingTop: top }]}>
      <Animated.ScrollView
        horizontal
        pagingEnabled
        showsHorizontalScrollIndicator={false}
        onScroll={scroll}
        scrollEventThrottle={16}
        style={styles.fill}
      >
        {[<Now key="now" />, <Then key="then" />, <Direct key="direct" />].map((picture, index) => (
          <Picture key={picture.key} width={width} label={PICTURES[index]!}>
            {picture}
          </Picture>
        ))}
      </Animated.ScrollView>
      <Sheet style={[styles.sheet, { paddingBottom: bottom + 12 }]}>
        <View style={styles.words} accessibilityLiveRegion="polite">
          <Text kind="welcome" accessibilityRole="header" style={styles.title}>
            {WORDS[at]![0]}
          </Text>
          <Text kind="paragraph" color="textQuiet" style={styles.say}>
            {WORDS[at]![1]}
          </Text>
          <PageDots page={page} />
          <View style={styles.add}>
            <Button label="Add a machine" onPress={add} />
          </View>
        </View>
      </Sheet>
    </View>
  );
}

const PICTURES = [
  'A picture of the memory of a machine, with the programs that use it',
  'A picture of the history of a machine at 03:12, with what ran then',
  'A picture of the list of machines, each connected directly',
];

/** Cut off at the sheet. Only to look at. */
function Picture({ width, label, children }: { width: number; label: string; children: ReactNode }) {
  return (
    <View accessible accessibilityLabel={label} style={{ width }}>
      <View pointerEvents="none" importantForAccessibility="no-hide-descendants" style={styles.picture}>
        {children}
      </View>
    </View>
  );
}

// The sample machines of the design. The phone connects to nothing before a machine was added.

const HOUR = 3_600_000;
const wave = (at: number, middle: number, far: number, by: number) =>
  middle + far * Math.sin(at / by) + (far / 3) * Math.sin(at / (by / 3.7));

const PROGRAMS = [
  ['ollama', '14.2', 14.2],
  ['postgres', '8.6', 8.6],
  ['java', '6.4', 6.4],
  ['ffmpeg', '3.9', 3.9],
  ['node', '2.8', 2.8],
  ['others', '3.1', 3.1],
] as const;

const MEMORY = Array.from({ length: 61 }, (_, second) => ({
  time: second * 1000,
  values: PROGRAMS.map(([, , gb], part) => wave(second, gb, gb / 14, 7 + part * 2)),
}));

function Now() {
  return (
    <View>
      <Headline name="Memory" value="39.0" unit="GB" below="61% of 64 GB">
        <View style={styles.legend}>
          <Legend
            parts={PROGRAMS.slice(0, 5).map(([name, value]) => ({ name, value }))}
            rest={{ name: PROGRAMS[5][0], value: PROGRAMS[5][1] }}
          />
        </View>
      </Headline>
      <LiveGraph samples={MEMORY} top={46} layers tall label="" />
      <Chips label="Measurement" options={['CPU', 'Memory', 'Network', 'Disks', 'Graphics card']} value="Memory" onChange={() => {}} />
    </View>
  );
}

const NIGHT = { from: 0, to: 8 * HOUR };
const MOMENT = 3.2 * HOUR;
const line = (middle: number, far: number, by: number, busy: number) =>
  Array.from({ length: 97 }, (_, step) => {
    const time = step * 5 * 60_000;
    const extra = time > 2.6 * HOUR && time < 3.8 * HOUR ? busy : 0;
    return { time, value: Math.max(0, wave(step, middle, far, by) + extra) };
  });

const LANES = [
  { name: 'CPU', points: line(18, 6, 5, 70), top: 100, value: () => ['92%'] as const },
  { name: 'Memory', points: line(62, 3, 9, 8), top: 100, value: () => ['71%'] as const },
  {
    name: 'Network',
    points: line(2, 1, 4, 0),
    second: line(3, 1.5, 6, 34),
    top: 50,
    value: () => [['0.4 ', ['down', 'accent'] as const, ', 37 MB/s ', ['up', 'accentSecond'] as const]] as const,
  },
];

const TICKS = [
  { time: 0, label: '00:00', align: 'left' as const },
  { time: 2 * HOUR, label: '02:00' },
  { time: 6 * HOUR, label: '06:00' },
];

function Then() {
  return (
    <View>
      <Headline name="Wed 23 Dec" value="03:12" />
      <Lanes range={NIGHT} lanes={LANES} ticks={TICKS} moment={MOMENT} onMoment={() => {}} />
      <SectionTitle title="What ran at 03:12" />
      <ProcessRow name="ffmpeg" title="ffmpeg" second="jellyfin" value="22.4 cores" other="6.2 GB" />
      <ProcessRow name="restic" title="restic" second="backup.service" value="4.1 cores" other="1.9 GB" />
    </View>
  );
}

const DAY = 24 * HOUR;
const MACHINES = [
  ['atlas', 34, 'Ubuntu', 'Direct, 192.168.1.20'],
  ['nova', 12, 'Fedora', 'Direct, 192.168.1.24'],
  ['pico', 7, 'Raspberry Pi OS', 'Direct, 192.168.1.31'],
  ['depot', 6, 'Debian', 'Direct, 192.168.1.60'],
  ['forge', 3, 'Debian', 'Tailscale, 100.84.12.31'],
] as const;

function Direct() {
  return (
    <View>
      <View style={styles.machines}>
        <Text kind="title">Machines</Text>
        <LiveMark state="live" />
      </View>
      {MACHINES.map(([name, cpu, system, way], index) => (
        <MachineRowSmall
          key={name}
          name={name}
          cpu={cpu}
          system={system}
          summary={way}
          graph={
            <Spark
              points={Array.from({ length: 49 }, (_, step) => ({
                time: step * (DAY / 48),
                value: wave(step + index * 9, cpu + 10, 9, 2 + index),
              }))}
              range={{ from: 0, to: DAY }}
              width={72}
              height={36}
            />
          }
        />
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  picture: { flex: 1, overflow: 'hidden', width: '100%', maxWidth: 600, alignSelf: 'center' },
  sheet: { flexGrow: 0, gap: 0, paddingTop: 24 },
  words: { paddingHorizontal: space.margin, width: '100%', maxWidth: 600, alignSelf: 'center' },
  // Two lines for each, so that the sheet keeps its height.
  title: { minHeight: 76 },
  say: { minHeight: 48, marginTop: 12, marginBottom: 16 },
  add: { marginTop: 24 },
  legend: { width: 140 },
  machines: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', padding: space.margin },
});
