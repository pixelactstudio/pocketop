// Only for development: every part in all kinds, with the sample data of the design, to compare
// pictures of them with it. Open pocketop://dev/parts?s=overview&t=light. The names of `s` are
// those of PAGES below. A release build cannot reach it.
import { Redirect, router, useLocalSearchParams } from 'expo-router';
import { useEffect, useState, type ReactNode } from 'react';
import { ScrollView, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { logoNames, SIGN_OF, type Kind as SignKind } from '@pocketop/client/kinds.ts';

import { AlertDot } from '@/ui/alert-dot';
import { AlertLine, CheckRow, Field, FoldRow, OptionRow, ReceiverRow, Result, RuleRow, Sentence, Word } from '@/ui/alerts';
import { Count, LiveMark, Tabs, TopBar, type Tab } from '@/ui/bars';
import { Button, Chip, Chips, IconButton, Segments } from '@/ui/button';
import { CheckBox, Switch } from '@/ui/controls';
import { CodeBecomesGauge, CodeCells, Command, PageDots, Viewfinder } from '@/ui/first-run';
import { DayCell, SmallMonth, Steps, ThirtyDays, type Level } from '@/ui/graphs/days';
import { GapSign, KeyLine, TimeAxis, TwoFigures, type Tick } from '@/ui/graphs/frame';
import { Grip, Lane, Lanes, type LaneData } from '@/ui/graphs/lanes';
import { LimitGraph, LimitGrip } from '@/ui/graphs/limit';
import { LiveGraph, type Sample } from '@/ui/graphs/live';
import type { Point } from '@/ui/graphs/path';
import { Moment, RecordedGraph } from '@/ui/graphs/recorded';
import { Spark } from '@/ui/graphs/spark';
import { Logo, WordMark } from '@/ui/logo';
import { SYSTEMS } from '@/ui/logos';
import { LogLine, LogText, NewLines } from '@/ui/logs';
import { AddMachineRow, CpuCircle, LineAboveList, MachineRow, MachineRowEmpty, MachineRowSmall } from '@/ui/machine-row';
import { Circle, Mark, SystemMark } from '@/ui/mark';
import { NotAllowed, Toast, TooOld } from '@/ui/notes';
import { IgnoredRow, NotificationRow, StateWord, Swipe, SwipeBack } from '@/ui/notifications';
import {
  ContainerRow,
  EventRow,
  FactRow,
  FileRow,
  FootLine,
  ListRow,
  PlaceTitle,
  PortRow,
  ProcessRow,
  SectionTitle,
  TreeRow,
  WaitingRow,
} from '@/ui/rows';
import { Question, Sheet, SheetOverPage } from '@/ui/sheet';
import { Figure, Headline, Legend, NamesAndValues, SmallFigure, Threads } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space, ThemeSetting, useTheme } from '@/ui/theme';
import { StatusLine } from '@/ui/status-line';
import { BarRow, ShareRow, TitleOfTwoColumns, TwoValuesRow } from '@/ui/values';

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** Wednesday 23 December 2026, 08:14: the sample world of the design. */
const NOW = new Date(2026, 11, 23, 8, 14).getTime();
const LAST_DAY = { from: NOW - DAY, to: NOW };
const at = (hours: number, minutes = 0) => new Date(2026, 11, 23, hours, minutes).getTime();

/** The same numbers in every picture. */
function random(seed: number) {
  let state = seed;
  return () => {
    state = (state * 48271) % 2147483647;
    return state / 2147483647;
  };
}

/** A curve that wanders around `middle`, with rare peaks. */
function curve(seed: number, count: number, range: { from: number; to: number }, middle: number, wander: number, peaks = 0): Point[] {
  const next = random(seed);
  let value = middle;
  return Array.from({ length: count }, (_, i) => {
    value += (next() - 0.5) * wander + (middle - value) * 0.15;
    const peak = next() < peaks ? next() * 45 : 0;
    return { time: range.from + ((range.to - range.from) * i) / (count - 1), value: Math.max(0.5, value + peak) };
  });
}

/** A rise around 03:12, as on all screens of the day. */
const night = (points: Point[], by: number) =>
  points.map((point) => ({ ...point, value: point.value + by * Math.max(0, 1 - Math.abs(point.time - at(3, 12)) / HOUR) }));

const DAY_TICKS: Tick[] = [
  { time: at(-12), label: '12:00' },
  { time: at(-6), label: '18:00' },
  { time: at(0), label: '00:00' },
  { time: at(6), label: '06:00' },
];
const WEEK = { from: NOW - 7 * DAY, to: NOW };
const WEEK_TICKS: Tick[] = ['Thu', 'Fri', 'Sat', 'Sun', 'Mon', 'Tue'].map((label, i) => ({
  time: at(12) - (6 - i) * DAY,
  label,
}));
const WEEK_DAYS = Array.from({ length: 7 }, (_, i) => at(0) - i * DAY);
const clock = (time: number) => `${String(new Date(time).getHours()).padStart(2, '0')}:${String(new Date(time).getMinutes()).padStart(2, '0')}`;

/** One value a second, so that the line can be seen moving. */
function useTicking(make: (second: number) => number[], running = true): Sample[] {
  const [samples, setSamples] = useState<Sample[]>(() =>
    Array.from({ length: 62 }, (_, i) => ({ time: NOW + (i - 61) * 1000, values: make(i) })),
  );
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(
      () =>
        setSamples((before) => {
          const time = before.at(-1)!.time + 1000;
          return [...before.slice(-63), { time, values: make(Math.round((time - NOW) / 1000) + 61) }];
        }),
      1000,
    );
    return () => clearInterval(timer);
    // `make` is new on every render and always gives the same for a second.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [running]);
  return samples;
}

const wave = (i: number) => Math.max(3, 34 + Math.sin(i / 3.7) * 10 + Math.sin(i / 1.3) * 6 + Math.sin(i / 11) * 9);

function Page({ top, tabs, children }: { top?: ReactNode; tabs?: Tab; children: ReactNode }) {
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  return (
    <View style={[styles.fill, { backgroundColor: theme.stage, paddingTop: top ? 0 : insets.top }]}>
      {top}
      <ScrollView contentContainerStyle={styles.grow}>{children}</ScrollView>
      {tabs ? (
        <View style={styles.tabs}>
          <Tabs value={tabs} alerts={{ count: 1, critical: false }} onChange={() => {}} />
        </View>
      ) : null}
    </View>
  );
}

const nothing = () => {};
const more = <IconButton icon="more" label="More" onPress={nothing} />;

function Machines() {
  const spark = (seed: number, middle: number, wander: number, peaks: number) => (
    <Spark points={curve(seed, 90, LAST_DAY, middle, wander, peaks)} range={LAST_DAY} />
  );
  return (
    <Page
      top={
        <TopBar
          start
          title="Machines"
          actions={
            <>
              <IconButton icon="bell" label="Notifications" isNew onPress={nothing} />
              <IconButton icon="settings" label="Settings" onPress={nothing} />
            </>
          }
        />
      }
    >
      <StatusLine color="accent" text="A new version is out" action="Update" onPress={nothing} onClose={nothing} near />
      <StatusLine color="warningFill" text="Tailscale is off" action="Turn on" onPress={nothing} />
      <LineAboveList text="5 machines" note="CPU, last 24 hours" />
      <Sheet>
        <View>
          <MachineRow name="forge" cpu={3} system="Debian 13" kernel="6.12" longterm memory="52%" disk={{ name: 'Disk /', value: '47%' }} alert={{ severity: 'critical' }} graph={spark(3, 8, 2, 0.02)} />
          <MachineRow name="atlas" cpu={34} system="Ubuntu 26.04" kernel="7.0" memory="61%" disk={{ name: '/srv/media', value: '91%' }} heat="61 °C" alert={{ severity: 'warning' }} graph={spark(34, 14, 5, 0.05)} />
          <MachineRow name="nova" cpu={12} system="Fedora 44" kernel="7.2" memory="44%" disk={{ name: '/home', value: '58%' }} heat="44 °C" graph={spark(12, 12, 9, 0.04)} />
          <MachineRow name="pico" cpu={7} system="Raspberry Pi OS" kernel="6.18" longterm memory="29%" disk={{ name: 'Disk /', value: '38%' }} heat="58 °C" graph={spark(7, 6, 3, 0.08)} />
          <MachineRow name="drift" state="offline" system="Windows 11" kernel="25H2" words="Offline, seen 06:10" />
          <AddMachineRow onPress={nothing} />
        </View>
      </Sheet>
    </Page>
  );
}

function Overview() {
  const samples = useTicking((i) => [wave(i)]);
  const [chosen, setChosen] = useState('CPU');
  return (
    <Page tabs="overview" top={<TopBar title="atlas" onBack={nothing} onSwitch={nothing} live="live" actions={more} />}>
      <AlertLine severity="warning" text="Disk /srv/media: 91% used" since="since 05:20" onPress={nothing} />
      <Headline name="CPU" value="34%" below="Load 11.2   9.8   8.1" onPress={nothing}>
        <Figure name="Highest today" value="92%" unit="at 03:12" />
      </Headline>
      <LiveGraph samples={samples} top={100} scale={{ upper: '100%', middle: '50%' }} label="CPU over the last minute" />
      <Chips label="What the graph shows" options={['CPU', 'Memory', 'Network', 'Disks', 'Graphics card']} value={chosen} onChange={setChosen} />
      <Sheet tabs>
        <View>
          <ListRow icon="memory" title="Memory" second="61% of 64 GB" value="39.0 GB" onPress={nothing} />
          <ListRow icon="network" title="Network" second="1.9 MB/s up, enp5s0" value="8.4 MB/s" unit="down" onPress={nothing} />
          <ListRow icon="disk" title="Disks" second="14.6 of 16.0 TB on /srv/media" sign="warning" value="91%" onPress={nothing} />
          <ListRow icon="graphics" title="Graphics card" second="7.1 of 12 GB, 58 °C, 44 W" value="48%" onPress={nothing} />
          <ListRow icon="heat" title="Temperatures" second="Processor, limit 95 °C" value="61 °C" onPress={nothing} />
          <ListRow icon="power" title="Power" second="0.94 kWh today" value="114 W" onPress={nothing} />
        </View>
        <View>
          <SectionTitle title="Busiest now" link={{ label: 'All 412', onPress: nothing }} />
          <ProcessRow name="ffmpeg" title="ffmpeg" second="jellyfin" value="6.1 cores" other="3.9 GB" onPress={nothing} />
          <ProcessRow name="postgres" title="postgres" second="postgresql.service" value="1.5 cores" other="8.6 GB" onPress={nothing} />
          <ProcessRow name="node" title="node" second="shop" value="1.0 cores" other="2.8 GB" onPress={nothing} />
          <ProcessRow name="ollama" title="ollama" second="ollama.service" value="0.9 cores" other="14.2 GB" onPress={nothing} />
        </View>
        <View>
          <ListRow icon="health" title="Health" value="9 of 10 fine" onPress={nothing} />
          <ListRow icon="ports" title="Open ports" value="9" onPress={nothing} />
          <ListRow icon="logs" title="Logs" onPress={nothing} />
        </View>
        <FootLine system="Ubuntu 26.04" kernel="Linux 7.0" up="up 43 days" />
      </Sheet>
    </Page>
  );
}

/** The parts of the memory of atlas in GB, the largest first, everything else last. */
const memoryAt = (i: number) =>
  [14.2, 8.6, 6.4, 3.9, 2.8, 3.1].map((value, part) => value * (1 + Math.sin(i / (5 + part) + part) * 0.04));

const SHARES = [
  { name: 'ollama', part: '22%', value: '14.2 GB', share: 1, color: 'layer1' },
  { name: 'postgres', part: '13%', value: '8.6 GB', share: 0.605, color: 'layer2' },
  { name: 'java', part: '10%', value: '6.4 GB', share: 0.45, color: 'layer3' },
  { name: 'ffmpeg', part: '6%', value: '3.9 GB', share: 0.275, color: 'layer4' },
  { name: 'node', part: '4%', value: '2.8 GB', share: 0.197, color: 'layer5' },
] as const;

function Memory() {
  const samples = useTicking(memoryAt);
  const [span, setSpan] = useState('Day');
  const [moment, setMoment] = useState(at(3, 12));
  const parts = night(curve(5, 206, LAST_DAY, 37, 1.5), 8);
  const recorded: Sample[] = parts.map(({ time, value }) => ({
    time,
    values: [0.36, 0.22, 0.16, 0.1, 0.07, 0.09].map((share) => share * value),
  }));
  const totalAt = (time: number) => recorded.find((sample) => sample.time >= time)?.values.reduce((sum: number, value) => sum + (value ?? 0), 0) ?? 0;
  return (
    <Page top={<TopBar title="Memory" sub="atlas" onBack={nothing} live="live" />}>
      <Headline value="39.0" unit="GB" below="61% of 64 GB">
        <SmallFigure value="25.0 GB" label="available" />
      </Headline>
      <LiveGraph samples={samples} top={64} layers tall scale={{ upper: '64 GB' }} label="Memory by program over the last minute" />
      <View style={styles.onStage}>
        <SectionTitle title="Using it now" link={{ label: 'All 412', onPress: nothing }} />
        {SHARES.map((row) => (
          <ShareRow key={row.name} {...row} onPress={nothing} />
        ))}
        <ShareRow name="+" title="Everything else" part="5%" value="3.1 GB" share={0.22} color="layerRest" />
        <BarRow title="Swap" value="15%" beside="1.2 of 8 GB" share={0.15} />
      </View>
      <Sheet>
        <View>
          <SectionTitle title="Recorded" />
          <View style={styles.inset}>
            <Segments label="Span" options={['Hour', 'Day', 'Week', 'Month', 'Year']} value={span} onChange={setSpan} />
          </View>
          <View style={styles.figures}>
            <TwoFigures figures={[{ name: 'Average', value: '58%' }, { name: 'Peak', value: '71%' }]} />
          </View>
          <RecordedGraph
            kind="layers"
            range={LAST_DAY}
            samples={recorded}
            top={64}
            scale={{ upper: '64 GB' }}
            ticks={DAY_TICKS}
            moment={moment}
            onMoment={setMoment}
            format={(time) => [clock(time), `${Math.round((totalAt(time) / 64) * 100)}%`]}
            label="Memory over the last day"
          />
          <ListRow icon="history" title={`What ran at ${clock(moment)}`} second="ollama, ffmpeg, postgres" onPress={nothing} />
        </View>
      </Sheet>
    </Page>
  );
}

const lane = (name: string, seed: number, top: number, scale: string, value: LaneData['value'], middle: number, wander: number, rise: number, peaks = 0): LaneData => ({
  name,
  top,
  scale,
  value,
  points: night(curve(seed, 200, LAST_DAY, middle, wander, peaks), rise),
  onOpen: nothing,
});

const LANES: LaneData[] = [
  lane('CPU', 11, 100, '100%', () => ['92%'], 16, 9, 70, 0.03),
  lane('Memory', 12, 100, '100%', () => ['71%'], 58, 2, 14),
  {
    ...lane('Network', 13, 50, '50 MB/s', () => [['0.4 ', ['down', 'accent'], ', 37 MB/s ', ['up', 'accentSecond']]], 1, 0.6, 0),
    second: night(curve(14, 200, LAST_DAY, 1.5, 1), 36),
  },
  {
    ...lane('Disk', 15, 250, '250 MB/s', () => [['73 ', ['read', 'accent'], ', 11 MB/s ', ['written', 'accentSecond']]], 20, 25, 60, 0.05),
    second: curve(16, 200, LAST_DAY, 9, 4),
  },
  lane('Graphics card', 17, 100, '100%', () => ['84%'], 8, 5, 70, 0.02),
  lane('Temperature', 18, 100, '100 °C', () => ['78 °C'], 45, 3, 30),
];

function History() {
  const [span, setSpan] = useState('Day');
  const [moment, setMoment] = useState(at(3, 12));
  return (
    <Page tabs="history" top={<TopBar title="atlas" onBack={nothing} onSwitch={nothing} actions={more} />}>
      <View style={styles.span}>
        <Segments label="Span" options={['Day', 'Week', 'Month', 'Year']} value={span} onChange={setSpan} />
      </View>
      <Headline name="Wed 23 Dec" value={clock(moment)} onPress={nothing}>
        <View style={styles.steps}>
          <IconButton icon="earlier" label="The day before" onPress={nothing} />
          <IconButton icon="next" label="The day after" off onPress={nothing} />
        </View>
      </Headline>
      <Lanes
        range={LAST_DAY}
        lanes={LANES}
        events={[
          ...[-13, -11.2, -6, 1.8, 2.9, 3.4, 8].map((hours) => ({ time: at(0) + hours * HOUR, severity: 'info' as const })),
          { time: at(5, 20), severity: 'warning' as const },
        ]}
        onOpenEvents={nothing}
        ticks={DAY_TICKS}
        moment={moment}
        onMoment={setMoment}
      />
      <Sheet tabs>
        <View>
          <SectionTitle title={`What ran at ${clock(moment)}`} link={{ label: 'All 398', onPress: nothing }} />
          <ProcessRow name="ffmpeg" title="ffmpeg" second="jellyfin" value="22.4 cores" other="6.2 GB" onPress={nothing} />
          <ProcessRow name="restic" title="restic" second="backup.service" value="4.1 cores" other="1.9 GB" onPress={nothing} />
          <ProcessRow name="postgres" title="postgres" second="postgresql.service" value="1.2 cores" other="8.4 GB" onPress={nothing} />
          <ProcessRow name="node" title="node" second="shop" value="0.4 cores" other="2.7 GB" onPress={nothing} />
        </View>
        <View>
          <SectionTitle title="What used the most" note="CPU time" />
          <ShareRow name="ffmpeg" part="42%" value="81 h" share={1} onPress={nothing} />
          <ShareRow name="postgres" part="17%" value="33 h" share={0.41} onPress={nothing} />
          <ShareRow name="node" part="12%" value="23 h" share={0.29} onPress={nothing} />
          <ListRow icon="overview" title="By memory, disk, data, user, address" onPress={nothing} />
        </View>
        <View>
          <SectionTitle title="Events" link={{ label: 'All 10', onPress: nothing }} />
          <EventRow icon="service" title="backup.service started" time="08:02" onPress={nothing} />
          <EventRow severity="warning" title="Disk /srv/media: 91% used" time="05:20" onPress={nothing} />
          <EventRow icon="service" title="backup.service stopped" time="03:40" onPress={nothing} />
        </View>
        <Text color="textFaint" style={styles.inset}>
          Recorded every 10 s, processes every 30 s
        </Text>
      </Sheet>
    </Page>
  );
}

/** A night job every other day: what a rule about the CPU would have seen. */
const SPIKES = curve(21, 500, WEEK, 17, 14, 0.04).map((point) => {
  const day = Math.floor((point.time - WEEK.from) / DAY);
  const into = (point.time - WEEK.from) % DAY;
  const tall = [0, 1, 2, 3, 6].includes(day) && Math.abs(into - DAY * 0.7) < 1.5 * HOUR ? 55 + day * 3 : 0;
  return { ...point, value: Math.min(97, point.value + tall) };
});

function Rule() {
  const [limit, setLimit] = useState(70);
  const [name, setName] = useState('busy at night');
  const [open, setOpen] = useState(false);
  const count = SPIKES.filter((point, i) => point.value > limit && !(i && SPIKES[i - 1]!.value > limit)).length;
  return (
    <Page top={<TopBar title="New rule" sub="atlas" onBack={nothing} />}>
      <Headline name="Would have fired" value={String(count)} unit="times in 7 days" />
      <LimitGraph
        range={WEEK}
        points={SPIKES}
        top={100}
        limit={limit}
        onLimit={setLimit}
        format={(value) => `${value}%`}
        scale={{ upper: '100%' }}
        ticks={WEEK_TICKS}
        upright={WEEK_DAYS}
        label="CPU use of the last 7 days"
      />
      <View style={styles.gap} />
      <Sheet>
        <View>
          <Sentence
            words={[
              { text: 'When the', part: null },
              { text: 'CPU use', part: 'what' },
              { text: 'is', part: null },
              { text: 'above', part: 'compare' },
              { text: `${limit}%`, part: 'number' },
              { text: 'for 10 min', part: 'lasting' },
            ]}
            onPress={nothing}
          />
          <Sentence
            words={[
              { text: 'send a', part: null },
              { text: 'warning', part: 'severity' },
              { text: 'to', part: null },
              { text: 'the usual receivers', part: 'notify' },
            ]}
            severity="warning"
            onPress={nothing}
          />
          <Field label="Name" value={name} onChangeText={setName} />
          <FoldRow title="More" second="A message every hour, nothing left out, the usual text" open={open} onPress={() => setOpen(!open)} />
          <View style={styles.action}>
            <Button label="Save" onPress={nothing} />
          </View>
        </View>
      </Sheet>
    </Page>
  );
}

const DISK = curve(31, 300, LAST_DAY, 84, 0.2).map((point, i) => ({ ...point, value: 83.6 + i * 0.026 + (point.value - 84) * 0.4 }));

function Alerts() {
  return (
    <Page tabs="alerts" top={<TopBar title="atlas" onBack={nothing} onSwitch={nothing} live="live" actions={more} />}>
      <Headline name="Disk /srv/media" value="91%" unit="used" alert="warning" below="media disk, since 05:20" onPress={nothing}>
        <SmallFigure value="2 h 54 min" label="firing" />
      </Headline>
      <LimitGraph
        range={LAST_DAY}
        points={DISK}
        top={95}
        bottom={80}
        limit={90}
        format={(value) => `${value}%`}
        scale={{ upper: '95%', lower: '80%' }}
        ticks={DAY_TICKS}
        label="Disk /srv/media over the last day"
      />
      <View style={styles.gap} />
      <Sheet tabs>
        <View>
          <SectionTitle title="Last 7 days" />
          <ListRow icon="warning" iconColor="warning" title="drkonqi-coredump-processor" second="Service failed, last Sun 11:23" value="14 times" onPress={nothing} />
          <ListRow icon="info" iconColor="textQuiet" title="ffmpeg" second="640% CPU, Sun 19:05" value="4 h 45 min" onPress={nothing} />
          <TimeAxis range={WEEK} ticks={WEEK_TICKS} width={412} />
        </View>
        <View>
          <ListRow icon="rules" title="Rules" second="10 on, 1 off" onPress={nothing} />
          <ListRow icon="receivers" title="Receivers" second="phone, family" onPress={nothing} />
          <ListRow icon="asleep" title="Quiet hours" second="None" onPress={nothing} />
        </View>
      </Sheet>
    </Page>
  );
}

/** A heading between the kinds of the pages that only show parts. */
const Kind = ({ children }: { children: string }) => (
  <Text kind="small" color="textFaint" style={styles.kind}>
    {children}
  </Text>
);

function Buttons() {
  const [tab, setTab] = useState('Processes');
  const [span, setSpan] = useState('Day');
  const [chip, setChip] = useState('Failed');
  const [on, setOn] = useState(true);
  const [sheet, setSheet] = useState<'menu' | 'question' | 'choose' | null>(null);
  const [toast, setToast] = useState(false);
  return (
    <Page top={<TopBar title="Buttons" sub="and choosing" onBack={nothing} live="connecting" />}>
      <View style={styles.pad}>
        <Button label="Add a machine" onPress={nothing} />
        <Button label="Ending ffmpeg" working onPress={nothing} />
        <Button label="Downloading 42%" share={0.42} onPress={nothing} />
        <Button label="Save" off onPress={nothing} />
        <Button label="Copy the command" kind="quiet" onPress={nothing} />
        <Button label="Restart" kind="quiet" icon="restart" onPress={nothing} />
        <Button label="End process" kind="dangerQuiet" icon="end" onPress={() => setSheet('question')} />
        <Button label="End process" kind="danger" onPress={() => setToast(true)} />
        <Button label="Restarting nginx" kind="danger" working onPress={nothing} />
        <View style={styles.line}>
          <Button label="Bring back" kind="small" onPress={() => setSheet('menu')} />
          <Button label="Largest size" kind="small" onPress={() => setSheet('choose')} />
          <Button label="Reading" kind="small" working onPress={nothing} />
          <IconButton icon="search" label="Search" onPress={nothing} />
          <IconButton icon="bell" label="Notifications" isNew onPress={nothing} />
          <IconButton icon="next" label="Later" off onPress={nothing} />
        </View>
        <View style={styles.line}>
          <Chip label="CPU" chosen onPress={nothing} />
          <Chip label="CPU" onPress={nothing} />
          <Chip label="Service" more onPress={nothing} />
          <Count count={1} />
          <Count count={12} critical />
          <Switch on={on} label="A switch" onChange={setOn} />
          <Switch on={!on} label="Another switch" onChange={(next) => setOn(!next)} />
          <CheckBox checked />
          <CheckBox checked={false} />
        </View>
        <View style={styles.line}>
          <LiveMark state="live" />
          <LiveMark state="connecting" />
          <LiveMark state="paused" />
          <LiveMark state="recorded" time="03:12" />
        </View>
        <Segments label="List" options={['Processes', 'Services', 'Containers']} value={tab} onChange={setTab} />
        <Segments label="Span" options={['Day', 'Week', 'Month', 'Year']} value={span} onChange={setSpan} />
      </View>
      <Chips label="Services shown" options={['All', 'Failed', 'Running', 'Stopped']} counts={{ All: 41, Failed: 1, Running: 28, Stopped: 12 }} value={chip} onChange={setChip} />
      <Chips label="Counted" options={['CPU time', 'Memory', 'Disk', 'Data']} value="Memory" onChange={nothing} end={<Chip label="App" more onPress={nothing} />} />
      <TopBar title="Processes" search={{ label: 'Search processes', value: 'web', onChange: nothing }} onBack={nothing} />
      <TopBar title="Logs" sub="atlas" onBack={nothing} live="paused" actions={<IconButton icon="resume" label="Read again" onPress={nothing} />} />
      <TopBar title="disk almost full" onBack={nothing} toggle={<Switch on label="Rule" onChange={nothing} />} />
      <Tabs value="alerts" alerts={{ count: 2, critical: true }} onChange={nothing} />
      <SheetOverPage visible={sheet === 'menu'} title="Machines" sub="Ubuntu 26.04, up 43 days" onClose={() => setSheet(null)}>
        <ListRow icon="service" title="About this machine" onPress={() => setSheet(null)} />
        <ListRow icon="rename" title="Rename and tags" onPress={() => setSheet(null)} />
        <ListRow icon="remove" title="Remove" danger onPress={() => setSheet(null)} />
      </SheetOverPage>
      <SheetOverPage visible={sheet === 'choose'} title="Largest size" sub="atlas keeps 412 MB now" onClose={() => setSheet(null)}>
        {['200 MB', '500 MB', '1 GB', '2 GB', '5 GB'].map((size) => (
          <OptionRow key={size} title={size} second={size === '500 MB' ? 'Comes with Pocketop' : undefined} chosen={size === '500 MB'} onPress={() => setSheet(null)} />
        ))}
        <OptionRow title="Another size" second="At least 10 MB" chosen={false} onPress={() => setSheet(null)} />
      </SheetOverPage>
      <SheetOverPage visible={sheet === 'question'} title="End ffmpeg?" onClose={() => setSheet(null)}>
        <Question text="Process 48211 on atlas. What it has not saved is lost." action={{ label: 'End process', kind: 'danger', onPress: () => setSheet(null) }} onCancel={() => setSheet(null)} />
      </SheetOverPage>
      {toast ? <Toast text="ffmpeg was ended" action={{ label: 'Undo', onPress: () => setToast(false) }} onDone={() => setToast(false)} /> : null}
    </Page>
  );
}

function Rows() {
  const theme = useTheme();
  const [on, setOn] = useState(false);
  return (
    <Page>
      <View style={[styles.sheet, { backgroundColor: theme.sheet }]}>
        <Kind>List row: normal, old, danger, switch</Kind>
        <ListRow icon="memory" title="Memory" second="61% of 64 GB" value="39.0 GB" onPress={nothing} />
        <ListRow icon="memory" title="Memory" second="61% of 64 GB" value="39.0 GB" old onPress={nothing} />
        <ListRow icon="memory" title="Memory" second="61% of 64 GB" value="39.0 GB" danger onPress={nothing} />
        <ListRow icon="lock" title="Lock with the fingerprint" toggle={{ on, onChange: setOn }} />
        <Kind>Process row: normal, old, failed, stopped, group, tree</Kind>
        <ProcessRow name="ffmpeg" title="ffmpeg" second="jellyfin" value="6.1 cores" other="3.9 GB" onPress={nothing} />
        <ProcessRow name="ffmpeg" title="ffmpeg" second="jellyfin" value="6.1 cores" other="3.9 GB" state="old" onPress={nothing} />
        <ProcessRow name="backup" kind="service" title="backup" second="backup.service" value="6.1 cores" other="3.9 GB" state="failed" onPress={nothing} />
        <ProcessRow name="ffmpeg" title="ffmpeg" second="jellyfin" state="stopped" onPress={nothing} />
        <ProcessRow name="postgresql" title="postgresql" second="service, 6 processes" value="1.5 cores" other="8.6 GB" fold="folded" onPress={nothing} />
        <ProcessRow name="postgresql" title="postgresql" second="service, 6 processes" value="1.5 cores" other="8.6 GB" fold="open" onPress={nothing} />
        {/* A family with nested siblings, and one that is deeper than the lines go. */}
        <TreeRow level={1} title="sway" second="4941" value="0.1 cores" other="150 MB" more onPress={nothing} />
        <TreeRow level={2} through={0b1} title="foot" second="5114" value="0 cores" other="12 MB" more onPress={nothing} />
        <TreeRow level={3} through={0b11} chosen title="fish" second="5287" value="0 cores" other="37 MB" more />
        <TreeRow level={4} through={0b111} title="cargo" second="5806" value="0.2 cores" other="130 MB" onPress={nothing} />
        <TreeRow level={5} through={0b111} title="rustc" second="5979" value="2.3 cores" other="422 MB" onPress={nothing} />
        <TreeRow level={3} through={0b11} title="fish, with a name that is far too long for one line" second="5301" value="0 cores" other="14 MB" onPress={nothing} />
        <TreeRow level={2} through={0b1} title="firefox" second="6325" value="0.5 cores" other="717 MB" onPress={nothing} />
        <TreeRow level={1} title="pipewire" second="7402" value="0 cores" other="6 MB" onPress={nothing} />
        <Kind>File, port, container, waiting</Kind>
        <FileRow name="Evening news.ts" path="/srv/media/tv" />
        <PortRow name="nginx" value="443" protocol="tcp" onPress={nothing} />
        <PlaceTitle title="Tailscale" count={8} addresses={['100.84.12.7', 'fd7a:115c:a1e0::3a01:5c22']} />
        <PortRow name="tailscaled" value="6 ports" second="443, 8443, 10000 to 10003" protocol="tcp" onPress={nothing} />
        <PortRow name="node" value="3000" protocol="tcp" second="Opened Tue 19:20" isNew onPress={nothing} />
        <ContainerRow name="jellyfin" status="Up 2 weeks (healthy)" cores={{ value: '6.2', share: 1 }} memory={{ value: '6.0 GB', share: 0.93 }} onPress={nothing} />
        <ContainerRow name="redis" status="Up 2 days (unhealthy)" state="unhealthy" cores={{ value: '0.4', share: 0.06 }} memory={{ value: '0.2 GB', share: 0.03 }} onPress={nothing} />
        <ContainerRow name="minio" status="Exited (0) 3 days ago" state="stopped" onPress={nothing} />
        <WaitingRow />
        <Kind>Events, facts, shares, values side by side</Kind>
        <EventRow title="backup.service started" time="08:02" onPress={nothing} />
        <EventRow severity="warning" title="Disk /srv/media: 91% used" time="05:20" />
        <EventRow severity="critical" title="Service nginx: failed, and a title that needs a second line to be read in full" time="05:20" />
        <SectionTitle title="Busiest now" note="CPU time" />
        <FactRow name="Service" value="backup.service" onPress={nothing} />
        <FactRow name="Kernel" value="Linux 6.12" longterm second="Changed, comes with 14 days" />
        <TitleOfTwoColumns title="Using it now" first="Down" last="Up" />
        <TwoValuesRow name="jellyfin" title="jellyfin" second="jellyfin" first="7.9 MB/s" last="0.4 MB/s" onPress={nothing} />
        <TwoValuesRow title="100.84.12.7" second="phone" first="7.9 MB/s" last="0.4 MB/s" />
        <BarRow title="/srv/media" value="91%" share={0.91} note="1.4 of 16.0 TB free" note2="186 MB/s read, 52 written" onPress={nothing} />
        <BarRow title="/srv/media" value="91%" share={0.91} sign="warning" note="1.4 of 16.0 TB free" onPress={nothing} />
        <BarRow title="/srv/media" value="97%" share={0.97} sign="critical" swatch="layer1" onPress={nothing} />
        <FootLine system="Debian 13" kernel="Linux 6.12" longterm up="up 43 days" />
        <NotAllowed title="This phone may not end processes" text="Only an administrator can permit it. On the machine, run:" command="sudo pocketop devices allow 3f9c2a --kill" onCopy={nothing} />
        <Kind>Marks of programs and systems</Kind>
        <View style={styles.wrap}>
          {[...logoNames(), 'pocketop', 'slack', 'gotify', 'email', 'webhook'].map((name) => (
            <Mark key={name} name={name} />
          ))}
          {Object.keys(SIGN_OF).map((kind) => (
            <View key={kind}>
              <Circle icon={SIGN_OF[kind as SignKind]} color="textQuiet" />
            </View>
          ))}
          <Mark name="nas" machine />
          {[...Object.keys(SYSTEMS), 'Windows 11'].map((system) => (
            <SystemMark key={system} system={system} />
          ))}
        </View>
      </View>
    </Page>
  );
}

function MachineParts() {
  const theme = useTheme();
  return (
    <Page>
      <View style={styles.pad}>
        <View style={styles.line}>
          <CpuCircle value={34} />
          <CpuCircle />
          <CpuCircle value={34} size="small" />
          <CpuCircle size="small" />
          <CpuCircle value={34} size="small" number={false} />
          <CpuCircle value={34} size="small" number={false} old />
          <CpuCircle value={34} old />
        </View>
        <View style={styles.line}>
          <CpuCircle value={80} />
          <CpuCircle value={95} />
          <CpuCircle value={80} size="small" />
          <CpuCircle value={95} size="small" />
          <AlertDot severity="warning" ground="stage" />
          <AlertDot severity="warning" seen ground="stage" />
          <AlertDot severity="critical" ground="stage" />
          <AlertDot severity="critical" seen ground="stage" />
        </View>
      </View>
      <View style={[styles.sheet, { backgroundColor: theme.sheet }]}>
        <MachineRow name="forge" state="warning" cpu={3} system="Debian 13" kernel="6.12" memory="52%" disk={{ name: 'Disk /', value: '47%' }} alert={{ severity: 'warning', seen: true, text: 'Disk /srv/media: 91% used', since: 'since 05:20' }} />
        <MachineRow name="atlas" state="connecting" />
        <MachineRow name="drift" state="offline" system="Windows 11" kernel="25H2" words="Offline, seen 06:10" />
        <MachineRow
          name="nova"
          state="refused"
          system="Fedora 44"
          kernel="7.2"
          words="Refused, seen Tue 18:40"
          todo={{ text: 'The machine does not know this phone any more. Run “pocketop pair” on it and pair again.', action: { label: 'Pair again', onPress: nothing } }}
        />
        <MachineRowEmpty />
        <AddMachineRow onPress={nothing} />
        <MachineRowSmall name="atlas" cpu={34} system="Ubuntu 26.04" summary="Memory 61%, disk 91%" alert={{ severity: 'warning' }} />
        <MachineRowSmall name="forge" cpu={95} system="Debian 13" summary="Memory 61%, disk 91%" alert={{ severity: 'critical' }} chosen />
        <MachineRowSmall name="drift" state="offline" system="Windows 11" summary="Offline, seen 06:10" />
        <AddMachineRow small onPress={nothing} />
      </View>
    </Page>
  );
}

function AlertParts() {
  const theme = useTheme();
  const [on, setOn] = useState(true);
  return (
    <Page>
      <AlertLine severity="warning" text="Disk /srv/media: 91% used" since="since 05:20" onPress={nothing} />
      <AlertLine severity="critical" text="Disk /srv/media: 91% used" since="since 05:20" onPress={nothing} />
      <AlertLine severity="connection" text="Connection lost" since="since 05:20" />
      <View style={[styles.sheet, { backgroundColor: theme.sheet }]}>
        <RuleRow icon="disk" name="disk almost full" when="Above 90%, below 10 GB free, for 10 min" on={on} onChange={setOn} onPress={nothing} />
        <RuleRow icon="disk" name="disk almost full" when="Above 90%, below 10 GB free, for 10 min" on={false} onChange={nothing} onPress={nothing} />
        <RuleRow icon="disk" name="disk almost full" when="Above 90%, below 10 GB free, for 10 min" on firing="warning" onChange={nothing} onPress={nothing} />
        <RuleRow icon="disk" name="disk almost full" when="Above 90%, below 10 GB free, for 10 min" on firing="critical" onPress={nothing} />
        <View style={[styles.line, styles.inset]}>
          <Word label="limit" text="90%" onPress={nothing} />
          <Word label="limit" text="90%" open onPress={nothing} />
          <Word label="limit" text="90%" wrong onPress={nothing} />
        </View>
        <Field label="Name" value="busy at night" />
        <Field label="Name" value="" placeholder="busy at night" />
        <Field label="Name" value="busy at night" code focused />
        <Field label="Name" value="phone" wrong="There is already a receiver “phone”." />
        <Field label="Condition" value="" code placeholder="cpu.used_percent > 90" />
        <OptionRow title="In use" value="91%" chosen onPress={nothing} />
        <OptionRow title="Warning" second="Each one gets its own alert" severity="warning" chosen={false} onPress={nothing} />
        <CheckRow name="ntfy" title="phone" second="ntfy" checked onChange={nothing} />
        <CheckRow name="email" title="family" second="email" checked={false} onChange={nothing} />
        <ReceiverRow name="ntfy" title="phone" second="ntfy" value="9 rules" onPress={nothing} />
        <ReceiverRow name="telegram" title="phone" value="9 rules" broken="ntfy, in the config file" onPress={nothing} />
        <Result kind="good" text="The test message was sent. Look whether it has arrived." />
        <Result kind="wrong" text="The test message was sent. Look whether it has arrived." />
        <Result kind="working" text="The test message was sent. Look whether it has arrived." />
        <Result kind="note" text="The test message was sent. Look whether it has arrived." />
        <FoldRow title="More" second="A message every hour, nothing left out, the usual text" open onPress={nothing} />
      </View>
    </Page>
  );
}

function Notified() {
  const theme = useTheme();
  const row = { title: 'Disk /srv/media: 91% used', machine: 'atlas', what: 'media disk', time: '05:20', onPress: nothing, onMore: nothing };
  return (
    <Page>
      <StateWord state="fine" word="Running" second="since 10 Nov">
        <SmallFigure value="1.5" label="cores" />
        <SmallFigure value="8.6 GB" label="memory" />
      </StateWord>
      <StateWord state="failed" word="Service nginx: failed" second="nginx down, since 06:52" onPress={nothing}>
        <SmallFigure value="1 h 22 min" label="firing" />
      </StateWord>
      <StateWord state="warning" word="Running" second="since 10 Nov" />
      <StateWord state="ended" word="Ended" second="Process 48211, at 08:14" />
      <StateWord state="asleep" word="Asleep" second="Radeon RX 7800 XT. Reading it would wake it." />
      <StateWord state="off" word="History is off" second="Nothing is recorded on this machine" />
      <StateWord state="failed" word="Failed" beside="since 06:52" second="A high performance web server and a reverse proxy server" />
      <View style={[styles.sheet, { backgroundColor: theme.sheet }]}>
        <NotificationRow {...row} severity="critical" isNew />
        <NotificationRow {...row} severity="warning" />
        <NotificationRow {...row} />
        <NotificationRow {...row} ended />
        <IgnoredRow title="Service bluetooth: failed" machine="nova" until="until it changes" onBringBack={nothing} />
        <SwipeBack does="ignore" />
        <SwipeBack does="keep" />
        <Swipe onIgnore={nothing} onKeep={nothing}>
          <NotificationRow {...row} severity="warning" title="Swipe me to the left or right" />
        </Swipe>
      </View>
    </Page>
  );
}

function LogParts() {
  const theme = useTheme();
  const [chip, setChip] = useState('All');
  const text = 'Device: /dev/sdb [SAT], 8 Currently unreadable (pending) sectors';
  return (
    <Page top={<TopBar title="Logs" sub="atlas" onBack={nothing} live="live" actions={<><IconButton icon="pause" label="Pause" onPress={nothing} /><IconButton icon="search" label="Search" onPress={nothing} /></>} />}>
      <Chips label="Lines shown" options={['All', 'Warnings', 'Errors']} value={chip} onChange={setChip} top={8} bottom={14} after={<Chip label="Service" more onPress={nothing} />} />
      <Chips label="Events shown" options={['All', 'Warnings', 'Alerts', 'Services', 'Ports', 'Phones']} counts={{ All: 45, Warnings: 2, Alerts: 5, Services: 34, Ports: 3, Phones: 2 }} value="All" onChange={nothing} top={10} />
      <View style={[styles.sheet, { backgroundColor: theme.sheet }]}>
        <LogLine time="08:12:58" source="smartd.service" text={text} onPress={nothing} />
        <LogLine time="08:12:58" source="smartd.service" text={text} severity="warning" onPress={nothing} />
        <LogLine time="08:12:58" source="smartd.service" text={text} severity="error" onPress={nothing} />
        <NewLines count={12} onPress={nothing} />
        <View style={styles.pad}>
          <LogText>connect ETIMEDOUT 203.0.113.80:443 payments.example.com</LogText>
        </View>
        <Question text="Process 48211 on atlas. What it has not saved is lost." action={{ label: 'Ending ffmpeg', kind: 'danger', working: true, onPress: nothing }} cancel="Close" onCancel={nothing} />
        <View style={styles.gap} />
        <Question text="Process 48211 on atlas. It did not end: not permitted." cancel="Close" onCancel={nothing} />
      </View>
    </Page>
  );
}

function Old() {
  return (
    <Page top={<TopBar title="Logs" sub="nova" onBack={nothing} />}>
      <Sheet>
        <View>
          <TooOld
            machine="nova"
            says="The version there cannot send its logs. Everything else works as before."
            needs="0.2.0"
            has="0.1.0"
            command="curl -fsSL https://pocketop.damnlabs.com/install.sh | sh"
            onCopy={nothing}
          />
        </View>
      </Sheet>
    </Page>
  );
}

function FirstRun() {
  const [code, setCode] = useState('K7QM4');
  const [found, setFound] = useState(false);
  const [again, setAgain] = useState(0);
  return (
    <Page>
      <View style={styles.pad}>
        <View style={styles.line}>
          <PageDots page={0} />
          <PageDots page={1} />
          <PageDots page={2} />
        </View>
        <Command command="pocketop pair" onCopy={nothing} />
        <CodeCells value={code} onChange={setCode} />
        <CodeCells value="K7QM4XPD" wrong onChange={nothing} />
        <View style={styles.line}>
          <Logo />
          <Logo one="#8888" />
          <Logo size="word" />
          <Logo size={24} />
          <Logo size={16} />
        </View>
        <WordMark />
        <WordMark width={96} one />
        <Button label={found ? 'Look again' : 'Found'} kind="quiet" onPress={() => setFound(!found)} />
        <View style={styles.middle}>
          <Viewfinder found={found} />
        </View>
        <Button label="Play the arrival again" kind="quiet" onPress={() => setAgain(again + 1)} />
        <View style={styles.middle}>
          <CodeBecomesGauge key={again} cpu={34} />
        </View>
      </View>
    </Page>
  );
}

const MONTH: Level[] = Array.from({ length: 31 }, (_, day) => (day > 22 ? 'ahead' : day === 9 || day === 10 ? 'off' : ((((day * 7) % 5) + 1) as Level)));
const MONTH_RANGE = { from: NOW - 30 * DAY, to: NOW };

function Graphs() {
  const theme = useTheme();
  const old = useTicking((i) => [wave(i)], false);
  const lines = useTicking((i) => [wave(i), wave(i + 40) / 4]);
  const filling = useTicking((i) => [wave(i)]).slice(-Math.min(62, 1 + (useTicking((i) => [i]).at(-1)!.values[0]! - 61)));
  const [moment, setMoment] = useState(at(3, 12));
  const two: Sample[] = night(curve(41, 200, LAST_DAY, 4, 3), 30).map((point, i) => ({
    time: point.time,
    values: [i > 60 && i < 90 ? null : point.value / 3, i > 60 && i < 90 ? null : point.value],
  }));
  const battery: Sample[] = curve(42, 200, { from: LAST_DAY.from, to: NOW - 2 * HOUR }, 50, 1).map((point, i) => ({
    time: point.time,
    values: [i < 110 ? 90 - i * 0.6 : null, i >= 109 ? 24.6 + (i - 109) * 0.55 : null],
  }));
  const bars: Sample[] = curve(43, 24, LAST_DAY, 30, 30).map((point) => ({ time: point.time, values: [point.value, point.value * 0.6] }));
  const format = (time: number) => [clock(time), '30%'] as const;
  return (
    <Page>
      <Kind>Old, two lines, filling from the right</Kind>
      <LiveGraph samples={old} top={100} old times={['06:09', '', '06:10']} scale={{ upper: '100%', middle: '50%' }} label="CPU before the connection was lost" />
      <LiveGraph samples={lines} top={100} scale={{ upper: '12 MB/s' }} label="Network down and up" />
      <LiveGraph samples={filling} top={100} scale={{ upper: '100%' }} label="CPU since the page was opened" />
      <Headline value="8.4" unit="MB/s down" keys below="1.9 MB/s up">
        <NamesAndValues caption="3 disks" rows={[{ name: '/', value: '47%' }, { name: '/srv/media', value: '91%', sign: 'warning' }, { name: '/home', value: '58%' }]} />
      </Headline>
      <Headline name="Memory" value="39.0" unit="GB" old below="61% of 64 GB">
        <Legend parts={SHARES.map((share) => ({ name: share.name, value: share.value.split(' ')[0]! }))} rest={{ name: 'rest', value: '3.1' }} />
      </Headline>
      <Headline name="CPU" value="92%" alert="critical" below="Load 11.2   9.8   8.1" />
      <Threads atLimit={0} busy={10} some={12} idle={10} />
      <View style={[styles.sheet, { backgroundColor: theme.sheet }]}>
        <KeyLine entries={[{ color: 'accent', name: 'Today' }, { color: 'layer4', name: 'Yesterday' }, { color: 'limit', name: 'Limit' }]} />
        <TwoFigures figures={[{ name: 'Received', value: '12.4', unit: 'GB', color: 'accent' }, { name: 'Sent', value: '3.1', unit: 'GB', color: 'accentSecond', second: { value: '37', unit: 'MB/s' } }]} />
        <Kind>Two lines with a gap, battery into the future, bars</Kind>
        <RecordedGraph range={LAST_DAY} samples={two} top={50} scale={{ upper: '50 MB/s' }} ticks={DAY_TICKS} moment={moment} onMoment={setMoment} format={format} gaps={[{ from: two[60]!.time, to: two[90]!.time, label: 'Asleep', time: '23:10 to 06:00' }]} label="Network over the last day" />
        <RecordedGraph range={{ from: LAST_DAY.from, to: NOW + 2 * HOUR }} samples={battery} colors={['accent', 'charging']} top={100} scale={{ upper: '100%' }} ticks={DAY_TICKS} until={{ time: NOW + HOUR, value: 100 }} onMoment={nothing} format={format} label="Battery" />
        <RecordedGraph kind="bars" range={{ from: LAST_DAY.from - HOUR / 2, to: NOW + HOUR / 2 }} samples={bars} top={70} scale={{ upper: '1 GB' }} ticks={DAY_TICKS} moment={bars[18]!.time} onMoment={nothing} format={format} label="Data per hour" />
        <View style={[styles.line, styles.inset]}>
          <Moment time="03:12" value="92%" />
          <Grip />
          <Grip now />
          <Grip held />
        </View>
        <View style={[styles.line, styles.inset]}>
          <LimitGrip value="90%" />
          <LimitGrip value="90%" held />
          <GapSign label="Asleep" time="23:10 to 06:00" ground="stage" />
          <GapSign label="Asleep" time="23:10 to 06:00" ground="sheet" />
          <GapSign label="Asleep" ground="stage" narrow />
        </View>
        <Lane lane={lane('Temperature', 18, 95, '95 °C', () => ['58 °C', 'of 95 °C'], 45, 3, 30)} range={LAST_DAY} />
        <Kind>Thirty days, months, days</Kind>
        <ThirtyDays
          range={MONTH_RANGE}
          parts={[
            { from: MONTH_RANGE.from, to: NOW - 20 * DAY, state: 'running' },
            { from: NOW - 20 * DAY, to: NOW - 19.8 * DAY, state: 'failed' },
            { from: NOW - 19.8 * DAY, to: NOW - 9 * DAY, state: 'running' },
            { from: NOW - 9 * DAY, to: NOW - 8.5 * DAY, state: 'stopped' },
            { from: NOW - 8.5 * DAY, to: NOW, state: 'running' },
          ]}
          ticks={[
            { time: MONTH_RANGE.from, label: '24 Nov', align: 'left' },
            { time: NOW - 19 * DAY, label: '4 Dec' },
            { time: NOW - 9 * DAY, label: '14 Dec' },
            { time: NOW, label: 'Today', align: 'right' },
          ]}
          label="Running 98% of the last 30 days, failed once"
        />
        <View style={[styles.line, styles.inset]}>
          <SmallMonth name="Nov" note="21%" days={MONTH} start={6} onPress={nothing} />
          <SmallMonth name="Dec" note="26%" days={MONTH} start={1} chosen onPress={nothing} />
        </View>
        <View style={styles.line}>
          {([1, 2, 3, 4, 5, 'off', 'ahead'] as const).map((level, i) => (
            <DayCell key={level} day={23 + i} level={level} today={i === 0} label={`Day ${23 + i}`} onPress={nothing} />
          ))}
        </View>
        <Steps labels={['less', '10', '15', '20', '30%']} />
      </View>
    </Page>
  );
}

const PAGES = {
  machines: Machines,
  overview: Overview,
  memory: Memory,
  history: History,
  rule: Rule,
  alerts: Alerts,
  buttons: Buttons,
  rows: Rows,
  'machine-rows': MachineParts,
  'alert-parts': AlertParts,
  notifications: Notified,
  logs: LogParts,
  'too-old': Old,
  'first-run': FirstRun,
  graphs: Graphs,
};

export default function Parts() {
  const { s, t } = useLocalSearchParams<{ s?: string; t?: string }>();
  if (!__DEV__) return <Redirect href="/" />;
  const Chosen = PAGES[s as keyof typeof PAGES];
  return (
    <ThemeSetting value={t === 'light' || t === 'dark' ? t : 'system'}>
      {Chosen ? (
        <Chosen key={`${s}-${t}`} />
      ) : (
        <Page top={<TopBar start title="Parts" />}>
          <Sheet>
            <View>
              {Object.keys(PAGES).map((page) => (
                <ListRow key={page} icon="app" title={page} onPress={() => router.setParams({ s: page })} />
              ))}
            </View>
          </Sheet>
        </Page>
      )}
    </ThemeSetting>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  grow: { flexGrow: 1 },
  tabs: { position: 'absolute', left: 0, right: 0, bottom: 0 },
  pad: { padding: space.margin, gap: space.inner },
  inset: { paddingHorizontal: space.margin },
  onStage: { paddingBottom: space.stage },
  figures: { paddingTop: space.margin, paddingBottom: space.sign },
  span: { paddingHorizontal: space.margin, paddingVertical: space.sign },
  steps: { flexDirection: 'row', paddingTop: 26 },
  gap: { height: space.mark },
  action: { paddingTop: 12, paddingHorizontal: space.margin, paddingBottom: space.sign },
  sheet: { paddingVertical: space.mark, gap: space.sign },
  line: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: space.inner },
  wrap: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: space.inner, paddingHorizontal: space.margin },
  middle: { alignItems: 'center' },
  kind: { paddingHorizontal: space.margin, paddingTop: space.mark },
});
