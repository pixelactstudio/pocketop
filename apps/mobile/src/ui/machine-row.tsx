// A machine on the start page and where many stand below each other, and its CPU circle.
import type { ReactNode } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import Svg, { Circle as SvgCircle } from 'react-native-svg';

import type { Form } from '../lib/form.ts';
import { AlertDot } from './alert-dot.tsx';
import { Button } from './button.tsx';
import { Icon, Spinner } from './icon.tsx';
import { Circle, SystemMark } from './mark.tsx';
import { LongtermMark, SIGNS } from './rows.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

const RING = {
  large: { size: 56, stroke: 4 },
  small: { size: 40, stroke: 3 },
};

/**
 * CPU now as a part of the whole machine, in percent without the sign. Blue, from 75 amber, from 90
 * red. It is about load, not about an alert. Without a value the machine has not answered.
 */
export function CpuCircle({
  value,
  size = 'large',
  old = false,
  number = true,
}: {
  /** 0 to 100. */
  value?: number | null;
  size?: keyof typeof RING;
  /** Read last, and not now. */
  old?: boolean;
  /** The ring alone, without the number. */
  number?: boolean;
}) {
  const theme = useTheme();
  const { size: box, stroke } = RING[size];
  const radius = (box - stroke) / 2;
  const around = 2 * Math.PI * radius;
  const known = value !== null && value !== undefined;
  const share = known ? Math.min(100, Math.max(0, value)) / 100 : 0;
  const load = old ? theme.old : value! >= 90 ? theme.critical : value! >= 75 ? theme.warningFill : theme.accent;
  return (
    <View
      accessible
      accessibilityLabel={known ? `CPU ${Math.round(value)} percent${old ? ', read before' : ''}` : 'CPU not known'}
      style={[styles.ring, { width: box, height: box }]}
    >
      <Svg width={box} height={box} style={StyleSheet.absoluteFill}>
        <SvgCircle cx={box / 2} cy={box / 2} r={radius} stroke={theme.track} strokeWidth={stroke} fill="none" />
        {share > 0 ? (
          <SvgCircle
            cx={box / 2}
            cy={box / 2}
            r={radius}
            stroke={load}
            strokeWidth={stroke}
            strokeLinecap="round"
            strokeDasharray={`${share * around} ${around}`}
            fill="none"
            // Starts at the top.
            transform={`rotate(-90 ${box / 2} ${box / 2})`}
          />
        ) : null}
      </Svg>
      {!known ? (
        <View style={[styles.none, { backgroundColor: theme.textFaint }]} />
      ) : number ? (
        <Text kind={size === 'large' ? 'circle' : 'circleSmall'} color={old ? 'textQuiet' : 'text'}>
          {Math.round(value)}
        </Text>
      ) : null}
    </View>
  );
}

export type MachineState = 'fine' | 'warning' | 'critical' | 'connecting' | 'offline' | 'refused';

const spoken = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(', ');

/** "forge, critical alert, new" */
const dotWords = (alert?: { severity: 'warning' | 'critical'; seen?: boolean }) =>
  alert && `${alert.severity} alert${alert.seen ? '' : ', new'}`;

/** Where the graph of a row begins, after the fold. */
const PAST_FOLD = 2 * space.margin;

/** On two pages, a row has its words before the fold and the last 24 hours past it. */
export type Beside = {
  /** The two sides of the fold, from the left of the window. */
  from: number;
  to: number;
  /** Of the graph. */
  width: number;
  /** Where the window is low, the rows stand closer. */
  low: boolean;
};

/** Nothing on one page. */
export function besideOf({ form, from, to, width }: { form: Form; from: number; to: number; width: number }): Beside | undefined {
  if (form === 'phone') return undefined;
  // On a table the fold runs across the rows, so they divide in the middle.
  const [end, start] = form === 'table' ? [width / 2, width / 2] : [from, to];
  return { from: end, to: start, width: width - start - PAST_FOLD - space.margin, low: form === 'wide' };
}

/** One place up or down. */
export type Move = (by: -1 | 1) => void;

/** For a screen reader, which cannot drag. */
const moveActions = (onMove?: Move) =>
  onMove && {
    accessibilityActions: [
      { name: 'up', label: 'Move up' },
      { name: 'down', label: 'Move down' },
    ],
    onAccessibilityAction: ({ nativeEvent }: { nativeEvent: { actionName: string } }) => {
      if (nativeEvent.actionName === 'up') onMove(-1);
      if (nativeEvent.actionName === 'down') onMove(1);
    },
  };

/** A machine on the start page, up to ten of them. */
export function MachineRow({
  name,
  state = 'fine',
  cpu,
  system,
  kernel,
  longterm = false,
  memory,
  disk,
  heat,
  words,
  todo,
  alert,
  graph,
  beside,
  onPress,
  onLongPress,
  onMove,
}: {
  name: string;
  state?: MachineState;
  cpu?: number | null;
  /** Such as "Ubuntu 26.04". */
  system?: string;
  kernel?: string;
  longterm?: boolean;
  /** Such as "61%". */
  memory?: string;
  /** The fullest disk. */
  disk?: { name: string; value: string };
  /** The hottest sensor, such as "61 °C". */
  heat?: string;
  /** Why there are no measurements, right of the name: "Offline, seen 06:10". */
  words?: string;
  /** What to do about it, below. */
  todo?: { text: string; action?: { label: string; onPress: () => void } };
  /** A rule fires. The words only stand here when the user keeps the alert in front. */
  alert?: { severity: 'warning' | 'critical'; seen?: boolean; text?: string; /** Such as "since 06:52". */ since?: string };
  /** The CPU of the last 24 hours, 92 by 48. With `beside`, as wide as that says and as high as `graphHeight`. */
  graph?: ReactNode;
  beside?: Beside;
  onPress?: () => void;
  onLongPress?: () => void;
  onMove?: Move;
}) {
  const theme = useTheme();
  const away = state === 'offline' || state === 'refused';
  const connecting = state === 'connecting';
  const live = !away && !connecting;
  const row = (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken(
        name,
        dotWords(alert),
        alert?.text,
        connecting ? 'connecting' : words,
        live && cpu !== null && cpu !== undefined && `CPU ${Math.round(cpu)} percent`,
        system,
        live && memory && `memory ${memory}`,
        live && disk && `${disk.name} ${disk.value}`,
        live && heat,
      )}
      onPress={onPress}
      onLongPress={onLongPress}
      {...moveActions(onMove)}
      style={({ pressed }) => [
        styles.machine,
        beside && (beside.low ? styles.lowRow : styles.besideRow),
        todo && styles.aboveTodo,
        pressed && { backgroundColor: theme.pressed },
      ]}
    >
      <View style={styles.circle}>
        <CpuCircle value={live ? cpu : null} />
        {alert ? (
          <View style={styles.dot}>
            <AlertDot severity={alert.severity} seen={alert.seen} />
          </View>
        ) : null}
      </View>
      <View style={[styles.content, beside?.low && styles.lowContent]}>
        <View style={[styles.head, live && graph && !beside ? styles.withGraph : null, beside?.low && styles.lowHead]}>
          <View style={styles.who}>
            <Text kind="section" color={away ? 'textQuiet' : 'text'} numberOfLines={1} ellipsizeMode="middle">
              {name}
            </Text>
            {connecting ? (
              <View style={styles.system}>
                <Spinner size={14} color="textQuiet" />
                <Text color="textQuiet">Connecting</Text>
              </View>
            ) : system ? (
              <View style={styles.system}>
                <SystemMark system={system} />
                <Text color="textQuiet" numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
                  {system}
                </Text>
                {kernel ? <Text color="textFaint">{kernel}</Text> : null}
                {longterm ? <LongtermMark /> : null}
              </View>
            ) : null}
          </View>
          {live && !beside ? graph : null}
          {words && !beside ? (
            <Text color="textQuiet" style={styles.why}>
              {words}
            </Text>
          ) : null}
        </View>
        {live ? (
          <View style={styles.measures}>
            {memory ? (
              <View style={[styles.measure, styles.memory]}>
                <Text color="textQuiet">Memory</Text>
                <Text kind="textMedium">{memory}</Text>
              </View>
            ) : null}
            {disk ? (
              <View style={[styles.measure, styles.disk]}>
                <Text color="textQuiet" numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
                  {disk.name}
                </Text>
                <Text kind="textMedium">{disk.value}</Text>
              </View>
            ) : null}
            {heat && !beside ? (
              <Text kind="textMedium" style={styles.heat}>
                {heat}
              </Text>
            ) : null}
          </View>
        ) : null}
        {alert?.text ? (
          <View style={styles.front}>
            <Icon name={SIGNS[alert.severity].icon} size={16} color={SIGNS[alert.severity].color} />
            <Text kind="secondLineMedium" color={SIGNS[alert.severity].color} numberOfLines={2} style={styles.grow}>
              {alert.text}
            </Text>
            {alert.since ? (
              <Text kind="secondLine" color="textQuiet">
                {alert.since}
              </Text>
            ) : null}
          </View>
        ) : null}
      </View>
      {beside ? (
        <View
          style={[
            styles.past,
            beside.low && styles.lowContent,
            { width: beside.width, marginLeft: beside.to - beside.from + PAST_FOLD },
            words ? styles.middle : null,
          ]}
        >
          {words ? (
            <Text color="textQuiet" style={styles.why}>
              {words}
            </Text>
          ) : live ? (
            <>
              <View style={{ height: graphHeight(beside) }}>{graph}</View>
              {heat ? <Text kind="textMedium">{heat}</Text> : null}
            </>
          ) : null}
        </View>
      ) : null}
    </Pressable>
  );
  if (!todo) return row;
  // Outside of the row, so that TalkBack finds its button.
  return (
    <View>
      {row}
      <View style={[styles.todo, beside && { marginRight: beside.width + PAST_FOLD + beside.to - beside.from }]}>
        <Text color="textQuiet">{todo.text}</Text>
        {todo.action ? (
          <View style={styles.start}>
            <Button kind="small" {...todo.action} />
          </View>
        ) : null}
      </View>
    </View>
  );
}

/** Of the graph of a row on two pages. */
export const graphHeight = ({ low }: Beside) => (low ? 44 : 56);

/** Before the first machine is there: the form of a row. */
export function MachineRowEmpty() {
  const theme = useTheme();
  const block = (width: number, height: number) => (
    <View style={{ width, height, borderRadius: height / 2, backgroundColor: theme.track }} />
  );
  return (
    <View accessible accessibilityLabel="No machine yet" style={styles.machine}>
      <CpuCircle />
      <View style={[styles.content, styles.emptyContent]}>
        <View style={styles.emptyWords}>
          {block(96, 12)}
          {block(136, 10)}
        </View>
        {block(76, 10)}
      </View>
    </View>
  );
}

/** The last row of the list of machines. */
export function AddMachineRow({ small = false, onPress }: { small?: boolean; onPress: () => void }) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel="Add a machine"
      onPress={onPress}
      style={({ pressed }) => [styles.add, small && styles.addSmall, pressed && { backgroundColor: theme.pressed }]}
    >
      {small ? (
        <Circle icon="add" />
      ) : (
        <View style={[styles.addCircle, { backgroundColor: theme.raised }]}>
          <Icon name="add" size={24} />
        </View>
      )}
      <Text kind={small ? 'rowName' : 'headlineName'} numberOfLines={1} ellipsizeMode="middle" style={styles.grow}>
        Add a machine
      </Text>
    </Pressable>
  );
}

/** The same machine where many stand below each other: the list, the search, the switcher. */
export function MachineRowSmall({
  name,
  state = 'fine',
  cpu,
  system,
  summary,
  alert,
  chosen = false,
  graph,
  beside,
  onPress,
  onLongPress,
  onMove,
}: {
  name: string;
  state?: MachineState;
  cpu?: number | null;
  system?: string;
  /** Such as "Memory 61%, disk 91%", or the alert that is kept in front. */
  summary: string;
  alert?: { severity: 'warning' | 'critical'; seen?: boolean };
  /** The machine that is open. */
  chosen?: boolean;
  /** The CPU of the last 24 hours, 72 by 36. With `beside`, as wide as that says. */
  graph?: ReactNode;
  beside?: Beside;
  onPress?: () => void;
  onLongPress?: () => void;
  onMove?: Move;
}) {
  const theme = useTheme();
  const live = state === 'fine' || state === 'warning' || state === 'critical';
  return (
    <View style={styles.smallPlace}>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ selected: chosen }}
        accessibilityLabel={spoken(
          name,
          dotWords(alert),
          live && cpu !== null && cpu !== undefined && `CPU ${Math.round(cpu)} percent`,
          system,
          summary,
        )}
        onPress={onPress}
        onLongPress={onLongPress}
        {...moveActions(onMove)}
        style={({ pressed }) => [
          styles.small,
          chosen && { backgroundColor: theme.raised },
          pressed && { backgroundColor: theme.pressed },
        ]}
      >
        <View>
          <CpuCircle size="small" value={live ? cpu : null} />
          {alert ? (
            <View style={styles.smallDot}>
              <AlertDot severity={alert.severity} seen={alert.seen} ground={chosen ? 'raised' : 'sheet'} />
            </View>
          ) : null}
        </View>
        <View style={styles.smallWords}>
          <View style={styles.system}>
            <Text kind="rowName" color={live ? 'text' : 'textQuiet'} numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
              {name}
            </Text>
            {system ? <SystemMark system={system} /> : null}
            {chosen ? <Icon name="done" size={18} /> : null}
          </View>
          <Text kind="secondLine" color="textQuiet" numberOfLines={1} ellipsizeMode="middle">
            {summary}
          </Text>
        </View>
        {beside ? (
          // The gap of a small row is 12, and not 16.
          <View style={{ width: beside.width, marginLeft: beside.to - beside.from + PAST_FOLD + space.sign }}>{live ? graph : null}</View>
        ) : live ? (
          graph
        ) : null}
      </Pressable>
    </View>
  );
}

/** Above a list of machines: how many there are, and what the small lines show. */
export function LineAboveList({ text, note, beside }: { text: string; note?: string; /** `note` then stands above the graphs. */ beside?: Beside }) {
  return (
    <View style={styles.above}>
      <Text
        color="textQuiet"
        numberOfLines={1}
        ellipsizeMode="middle"
        // The margin of the screen stands before it, and the gap of the line after it.
        style={beside ? { width: beside.to + PAST_FOLD - space.margin - space.inner } : styles.grow}
      >
        {text}
      </Text>
      {note ? <Text color="textQuiet">{note}</Text> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  grow: { flex: 1 },
  shrink: { flexShrink: 1 },
  ring: { alignItems: 'center', justifyContent: 'center' },
  none: { width: 8, height: 2, borderRadius: 1 },
  machine: { flexDirection: 'row', gap: space.margin, paddingVertical: 18, paddingHorizontal: space.margin },
  circle: { width: 56, height: 56 },
  dot: { position: 'absolute', left: -1, top: -1 },
  content: { flex: 1, gap: 10 },
  head: { flexDirection: 'row', alignItems: 'center', gap: space.mark, minHeight: 56 },
  withGraph: { minHeight: 48 },
  aboveTodo: { paddingBottom: 10 },
  // Under the words of the row: 16 to the edge, the circle of 56 and 16 between.
  todo: { paddingLeft: 88, paddingRight: space.margin, paddingBottom: 18, gap: 10 },
  start: { alignItems: 'flex-start' },
  front: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  system: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  // With large text the last value goes to a line of its own.
  measures: { flexDirection: 'row', flexWrap: 'wrap' },
  measure: { flexDirection: 'row', gap: 4 },
  memory: { minWidth: 100, paddingRight: 8 },
  // It does not shrink, or "Disk /" would be cut before the last value wraps. A long mount is cut at the row.
  disk: { flexGrow: 1, maxWidth: '100%', paddingRight: 8 },
  heat: { marginLeft: 'auto' },
  // The name and the words at its right give way to each other.
  who: { flexGrow: 1, flexShrink: 1 },
  why: { flexShrink: 1, textAlign: 'right' },
  besideRow: { paddingVertical: 16 },
  lowRow: { paddingVertical: 12 },
  lowContent: { gap: 6 },
  lowHead: { minHeight: 44 },
  past: { alignItems: 'flex-end', gap: 10 },
  middle: { justifyContent: 'center' },
  emptyContent: { justifyContent: 'center' },
  emptyWords: { gap: 10 },
  add: { minHeight: 84, flexDirection: 'row', alignItems: 'center', gap: space.margin, paddingHorizontal: space.margin },
  addSmall: { minHeight: 64, gap: space.mark },
  addCircle: { width: 56, height: 56, borderRadius: 28, alignItems: 'center', justifyContent: 'center' },
  smallPlace: { paddingHorizontal: 8 },
  small: { minHeight: 65, flexDirection: 'row', alignItems: 'center', gap: space.mark, borderRadius: 18, paddingVertical: 12, paddingHorizontal: 8 },
  smallDot: { position: 'absolute', left: -4, top: -4 },
  smallWords: { flex: 1, gap: 1 },
  above: { minHeight: 32, flexDirection: 'row', alignItems: 'center', gap: 8, paddingHorizontal: space.margin, paddingBottom: 12 },
});
