// Rows of the sheet. They have no card and no line around them.
import { useState, type PropsWithChildren, type ReactNode } from 'react';
import { Pressable, StyleSheet, useWindowDimensions, View, type AccessibilityRole, type AccessibilityState, type StyleProp, type ViewStyle } from 'react-native';
import type { Fallback } from '@pocketop/client/kinds.ts';

import { textLeft, treeBoxes } from '../lib/tree.ts';

import { Switch } from './controls.tsx';
import { Arrow, Icon, type IconName } from './icon.tsx';
import { Circle, Mark, SystemMark } from './mark.tsx';
import { useForm } from './panes.ts';
import { Text } from './text.tsx';
import { space, useTheme, type Color } from './theme.ts';

export type Severity = 'info' | 'warning' | 'critical';

export const SIGNS = {
  info: { icon: 'info', color: 'textQuiet' },
  warning: { icon: 'warning', color: 'warning' },
  critical: { icon: 'critical', color: 'critical' },
} as const;

/** A row that reads as one thing, and can be pressed when there is something to open. */
export function RowFrame({
  label,
  role,
  state,
  selected,
  onPress,
  onLongPress,
  style,
  children,
}: PropsWithChildren<{
  /** Says in words all that the row shows. */
  label: string;
  role?: AccessibilityRole;
  state?: AccessibilityState;
  /** In a list whose chosen row has its page beside it. */
  selected?: boolean;
  onPress?: () => void;
  onLongPress?: () => void;
  style?: StyleProp<ViewStyle>;
}>) {
  const theme = useTheme();
  if (!onPress && !onLongPress) {
    return (
      <View accessible accessibilityLabel={label} style={[styles.row, style]}>
        {children}
      </View>
    );
  }
  return (
    <Pressable
      accessibilityRole={role ?? 'button'}
      accessibilityState={selected === undefined ? state : { ...state, selected }}
      accessibilityLabel={label}
      disabled={state?.disabled}
      onPress={onPress}
      onLongPress={onLongPress}
      style={({ pressed }) => [styles.row, style, pressed && { backgroundColor: theme.pressed }]}
    >
      {selected ? <ChosenMark /> : null}
      {children}
    </Pressable>
  );
}

/** Lies behind the chosen row. */
export function ChosenMark() {
  const theme = useTheme();
  return <View style={[styles.this, { left: 8, backgroundColor: theme.raised }]} />;
}

/** The name of a row and its second line. */
export function Words({
  title,
  second,
  color = 'text',
  secondColor = 'textQuiet',
  lines = 1,
  secondLines = 1,
  beside,
  keeps,
  children,
}: PropsWithChildren<{
  title: string;
  second?: string;
  color?: Color;
  secondColor?: Color;
  /** Of the title. */
  lines?: number;
  secondLines?: number;
  /** After the title, such as a sign or a tag. */
  beside?: ReactNode;
  /** Never narrower than a good part of the row, so that the value gives way first. */
  keeps?: boolean;
}>) {
  // With large system text both lines may take one more, not a cut end.
  const large = useWindowDimensions().fontScale > 1.15;
  // Names of one kind differ at their end, so where there is one line, the middle gives way.
  const cut = (most: number) => ({ numberOfLines: most, ellipsizeMode: most === 1 ? ('middle' as const) : undefined });
  const name = (
    <Text kind="rowName" color={color} {...cut(large ? lines + 1 : lines)} style={beside ? styles.shrink : undefined}>
      {title}
    </Text>
  );
  return (
    <View style={[styles.words, keeps && styles.keeps]}>
      {beside ? (
        <View style={styles.nameLine}>
          {name}
          {beside}
        </View>
      ) : (
        name
      )}
      {second ? (
        <Text kind="secondLine" color={secondColor} {...cut(large ? secondLines + 1 : secondLines)}>
          {second}
        </Text>
      ) : null}
      {children}
    </View>
  );
}

/** What it is worth at the right, with a second value below it. */
export function Values({
  value,
  other,
  sign,
  color = 'text',
  otherColor = 'textQuiet',
}: {
  value: string;
  other?: string;
  sign?: Exclude<Severity, 'info'>;
  color?: Color;
  otherColor?: Color;
}) {
  return (
    <View style={styles.values}>
      <View style={styles.signLine}>
        {sign ? <Icon name={SIGNS[sign].icon} size={16} color={SIGNS[sign].color} /> : null}
        <Text kind="rowValue" color={color}>
          {value}
        </Text>
      </View>
      {other === undefined ? null : (
        <Text kind="secondLine" color={otherColor}>
          {other}
        </Text>
      )}
    </View>
  );
}

const spoken = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(', ');

/** A measurement or a page of the machine. */
export function ListRow({
  icon,
  title,
  lines,
  second,
  value,
  unit,
  sign,
  toggle,
  iconColor,
  arrow = true,
  old = false,
  danger = false,
  selected,
  onPress,
}: {
  icon: IconName;
  title: string;
  /** Of the title. */
  lines?: number;
  second?: string;
  value?: string;
  /** A quieter word after the value, such as "down". */
  unit?: string;
  sign?: Exclude<Severity, 'info'>;
  /** Instead of the arrow: something that is on or off. With `onPress`, the row and the switch are apart. */
  toggle?: { on: boolean; onChange: (on: boolean) => void; disabled?: boolean };
  /** Of the sign, such as that of a severity. */
  iconColor?: Color;
  /** False for a row that does something and does not open a page. */
  arrow?: boolean;
  /** The connection was lost. */
  old?: boolean;
  /** Takes something away and asks first. */
  danger?: boolean;
  /** See `RowFrame`. */
  selected?: boolean;
  onPress?: () => void;
}) {
  const color: Color = old ? 'textQuiet' : danger ? 'critical' : 'text';
  // A pane can be narrower than a phone. With large text, a long value then wraps and not the title
  // in the middle of a word.
  const large = useForm().form !== 'phone';
  const words = (
    <>
      <Circle icon={icon} color={old ? 'textQuiet' : danger ? 'critical' : (iconColor ?? 'text')} />
      <Words
        title={title}
        lines={lines}
        second={second}
        color={color}
        secondColor={old ? 'textFaint' : 'textQuiet'}
        keeps={large && value !== undefined}
      />
    </>
  );
  if (toggle && onPress) {
    return (
      <View>
        <RowFrame label={spoken(title, second)} selected={selected} onPress={onPress}>
          {words}
          <View style={styles.switchRoom} />
        </RowFrame>
        <View style={styles.switch} pointerEvents="box-none">
          <Switch on={toggle.on} label={title} disabled={toggle.disabled} onChange={toggle.onChange} />
        </View>
      </View>
    );
  }
  return (
    <RowFrame
      label={spoken(title, second, value, unit, sign, old && 'from before the connection was lost')}
      role={toggle ? 'switch' : undefined}
      state={toggle ? { checked: toggle.on, disabled: toggle.disabled } : undefined}
      selected={selected}
      onPress={toggle ? () => toggle.onChange(!toggle.on) : onPress}
    >
      {words}
      <View style={[styles.right, large && styles.shrink]}>
        {sign ? <Icon name={SIGNS[sign].icon} size={16} color={SIGNS[sign].color} /> : null}
        {value === undefined ? null : (
          <Text kind="rowValue" color={old ? 'textQuiet' : 'text'} style={large && styles.wraps}>
            {value}
            {unit ? (
              <Text kind="rowValue" color="textQuiet">
                {` ${unit}`}
              </Text>
            ) : null}
          </Text>
        )}
        {toggle ? <Switch on={toggle.on} /> : onPress && arrow ? <Arrow /> : null}
      </View>
    </RowFrame>
  );
}

/** A process, a service, a container, or their sum. The first value is the one of the sorting. */
export function ProcessRow({
  name,
  inside,
  kind,
  title,
  second,
  value,
  other,
  state,
  fold,
  selected,
  onPress,
}: {
  /** Of the program, for its mark. */
  name: string;
  /** See `Mark`. */
  inside?: string | null;
  kind?: Fallback;
  title: string;
  second?: string;
  value?: string;
  other?: string;
  /** `failed` and `stopped` for a service that does not run, `old` after a lost connection. */
  state?: 'failed' | 'stopped' | 'old';
  /** For a group in a list, which folds and unfolds. */
  fold?: 'folded' | 'open';
  /** See `RowFrame`. Such a row has no arrow. */
  selected?: boolean;
  onPress?: () => void;
}) {
  const old = state === 'old';
  const quiet = old || state === 'stopped';
  return (
    <RowFrame
      label={spoken(title, second, state === 'failed' && 'failed', state === 'stopped' && 'stopped', value, other)}
      state={fold ? { expanded: fold === 'open' } : undefined}
      selected={selected}
      onPress={onPress}
    >
      <Mark name={name} inside={inside} kind={kind} dim={old ? 0.6 : state === 'stopped' ? 0.5 : 1} />
      <Words
        title={title}
        second={second}
        color={quiet ? 'textQuiet' : 'text'}
        secondColor={old ? 'textFaint' : 'textQuiet'}
      />
      <View style={styles.right}>
        {value === undefined || state === 'stopped' ? null : (
          <Values
            value={value}
            other={other}
            sign={state === 'failed' ? 'critical' : undefined}
            color={state === 'failed' ? 'critical' : old ? 'textQuiet' : 'text'}
            otherColor={old ? 'textFaint' : 'textQuiet'}
          />
        )}
        {fold ? (
          <Arrow name={fold === 'open' ? 'fold' : 'unfold'} color="textQuiet" />
        ) : onPress && selected === undefined ? (
          <Arrow />
        ) : null}
      </View>
    </RowFrame>
  );
}

/** A process below the one that started it, with the lines that say so. */
export function TreeRow({
  level,
  more = false,
  through = 0,
  headless = false,
  chosen = false,
  title,
  second,
  value,
  other,
  selected,
  onPress,
}: {
  level: number;
  /** See `RowFrame`. */
  selected?: boolean;
  /** Another one follows on the same level, so the line goes on. */
  more?: boolean;
  /** The lines of the levels above that go on, see `treeRows`. */
  through?: number;
  /** Nothing stands above the first level, which then has no line. */
  headless?: boolean;
  /** The process one came from. */
  chosen?: boolean;
  title: string;
  second?: string;
  value: string;
  other?: string;
  onPress?: () => void;
}) {
  const theme = useTheme();
  const left = textLeft(level);
  return (
    <RowFrame
      label={spoken(`level ${level}`, chosen && 'the process you came from', title, second, value, other)}
      selected={selected}
      onPress={chosen ? undefined : onPress}
      style={[styles.tree, { paddingLeft: left }]}
    >
      {chosen ? <View style={[styles.this, { left: left - 12, backgroundColor: theme.raised }]} /> : null}
      {treeBoxes({ level, more, through }, theme.chevron, headless).map(({ key, style }) => (
        <View key={key} style={style} />
      ))}
      <Words title={title} second={second} />
      <View style={styles.right}>
        <Values value={value} other={other} />
        {chosen ? <View style={styles.noArrow} /> : <Arrow />}
      </View>
    </RowFrame>
  );
}

/** An open file: its name first, because the end of a long path says the most. */
export function FileRow({ name, path }: { name: string; path: string }) {
  return (
    <View accessible accessibilityLabel={`${name}, in ${path}`} style={styles.file}>
      <Text kind="rowName" numberOfLines={1} ellipsizeMode="middle">
        {name}
      </Text>
      <Text kind="secondLine" color="textQuiet" numberOfLines={1} ellipsizeMode="middle">
        {path}
      </Text>
    </View>
  );
}

/** A program that listens on one port, or on several. */
export function PortRow({
  name,
  inside,
  title = name,
  second,
  value,
  protocol,
  isNew = false,
  onPress,
}: {
  name: string;
  /** See `Mark`. */
  inside?: string | null;
  title?: string;
  second?: string;
  /** `443`, or `5 ports` with their numbers as the second line. */
  value: string;
  protocol: string;
  /** Was not there yesterday. */
  isNew?: boolean;
  onPress?: () => void;
}) {
  return (
    <RowFrame label={spoken(title, isNew && 'new', value.includes(' ') ? value : `port ${value}`, protocol, second)} onPress={onPress}>
      <Mark name={name} inside={inside} />
      <Words title={title} second={second} beside={isNew ? <Tag label="New" /> : undefined} />
      <View style={styles.right}>
        <Values value={value} other={protocol} />
        {onPress ? <Arrow /> : null}
      </View>
    </RowFrame>
  );
}

/** Marks something that was not there yesterday. */
export function Tag({ label }: { label: string }) {
  const theme = useTheme();
  return (
    <View style={[styles.tag, { backgroundColor: theme.chosen }]}>
      <Text kind="smallMedium" color="onChosen">
        {label}
      </Text>
    </View>
  );
}

/** Behind the version of a kernel that gets fixes for years. */
export function LongtermMark() {
  const theme = useTheme();
  return (
    <View accessible accessibilityLabel="long term support" style={[styles.lts, { backgroundColor: theme.raised }]}>
      <Text kind="smallMedium" color="textQuiet">
        LTS
      </Text>
    </View>
  );
}

/** A container. Its two bars compare it with the others: the largest is as long as the column. */
export function ContainerRow({
  name,
  image,
  title = name,
  status,
  cores,
  memory,
  state,
  selected,
  onPress,
}: {
  name: string;
  /** Says more about what it is than its name. */
  image?: string;
  title?: string;
  /** In the words of the engine. */
  status: string;
  /** `share` is 0 to 1 of the largest one of the list. */
  /** `says` for TalkBack when the first column shows something else than cores. */
  cores?: { value: string; share: number; says?: string };
  memory?: { value: string; share: number };
  state?: 'unhealthy' | 'stopped';
  /** See `RowFrame`. Such a row shows no arrow. */
  selected?: boolean;
  onPress?: () => void;
}) {
  const theme = useTheme();
  const stopped = state === 'stopped';
  return (
    <RowFrame
      label={spoken(
        title,
        status,
        state,
        !stopped && cores && (cores.says ?? `${cores.value} cores`),
        !stopped && memory && `${memory.value} of memory`,
      )}
      selected={selected}
      onPress={onPress}
      style={styles.container}
    >
      <Mark name={image ?? name} inside={name} kind="container" dim={stopped ? 0.5 : 1} />
      <Words
        title={title}
        second={status}
        color={stopped ? 'textQuiet' : 'text'}
        secondColor={state === 'unhealthy' ? 'warning' : 'textQuiet'}
        // Names from one project differ only at their end, which one line would cut off.
        lines={2}
        beside={state === 'unhealthy' ? <Icon name="warning" size={16} color="warning" /> : undefined}
      />
      <View style={styles.right}>
        {!stopped && cores && memory ? (
          <View style={styles.columns}>
            {(
              [
                [cores, theme.accent],
                [memory, theme.accentSecond],
              ] as const
            ).map(([column, color], index) => (
              <View key={index} style={styles.column}>
                <Text kind="rowValue" numberOfLines={1} style={styles.toRight}>
                  {column.value}
                </Text>
                <View style={styles.thinPlace}>
                  <View style={[styles.thin, { width: `${Math.min(1, column.share) * 100}%`, backgroundColor: color }]} />
                </View>
              </View>
            ))}
          </View>
        ) : null}
        {/* Its place stays, for the columns to stand below their titles. */}
        {onPress ? (
          <View style={selected !== undefined && styles.unseen}>
            <Arrow />
          </View>
        ) : null}
      </View>
    </RowFrame>
  );
}

/** The place of a row that is being read. It has the form of the row, so nothing jumps. */
export function WaitingRow() {
  const theme = useTheme();
  const block = (width: number, height: number) => (
    <View style={{ width, height, borderRadius: height / 2, backgroundColor: theme.raised }} />
  );
  return (
    <View accessible accessibilityLabel="Reading" style={styles.row}>
      <View style={[styles.waitingMark, { backgroundColor: theme.raised }]} />
      <View style={styles.waiting}>
        {block(108, 12)}
        {block(72, 10)}
      </View>
      {block(64, 12)}
    </View>
  );
}

/** Something that happened, with its time. */
export function EventRow({
  severity = 'info',
  icon,
  title,
  time,
  onPress,
}: {
  severity?: Severity;
  /** An event that is only information shows what it is about. */
  icon?: IconName;
  title: string;
  time: string;
  onPress?: () => void;
}) {
  const sign = SIGNS[severity];
  return (
    <RowFrame label={spoken(severity !== 'info' && severity, title, time)} onPress={onPress} style={styles.event}>
      <Circle icon={severity === 'info' && icon ? icon : sign.icon} color={sign.color} />
      <Words title={title} lines={3} />
      <Text color="textQuiet">{time}</Text>
    </RowFrame>
  );
}

/** Title of a group on the sheet. */
export function SectionTitle({
  title,
  link,
  note,
}: {
  title: string;
  /** Opens the whole list, such as "All 412". */
  link?: { label: string; onPress: () => void };
  /** Says what the values are, such as "CPU time". */
  note?: string;
}) {
  return (
    <View style={styles.section}>
      <Text kind="section" accessibilityRole="header" numberOfLines={1} style={styles.sectionTitle}>
        {title}
      </Text>
      {note ? <Text color="textQuiet">{note}</Text> : null}
      {link ? (
        <Pressable
          accessibilityRole="link"
          accessibilityLabel={`${link.label}, ${title}`}
          onPress={link.onPress}
          hitSlop={{ left: 12, right: 12 }}
          style={styles.link}
        >
          <Text kind="textMedium" color="accent">
            {link.label}
          </Text>
          <Arrow size={16} color="accent" />
        </Pressable>
      ) : null}
    </View>
  );
}

/** Title of a group of open ports. The addresses that it listens on are long, so the eye shows them. */
export function PlaceTitle({ title, count, addresses }: { title: string; count: number; addresses: string[] }) {
  const theme = useTheme();
  const [open, setOpen] = useState(false);
  return (
    <View style={styles.place}>
      <View style={styles.placeLine}>
        <Text kind="section" accessibilityRole="header" numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
          {title}
        </Text>
        <Text kind="section" color="textQuiet">
          {count}
        </Text>
        <View style={styles.grow} />
        <Pressable
          accessibilityRole="button"
          accessibilityState={{ expanded: open }}
          accessibilityLabel={`Addresses of ${title}`}
          onPress={() => setOpen(!open)}
          style={styles.eye}
        >
          <View style={[styles.eyeCircle, open && { backgroundColor: theme.raised }]}>
            <Icon name="eye" color={open ? 'text' : 'textQuiet'} />
          </View>
        </Pressable>
      </View>
      {open ? (
        <Text kind="logLine" color="textQuiet" selectable style={styles.addresses}>
          {addresses.join('\n')}
        </Text>
      ) : null}
    </View>
  );
}

/** Last line of the Overview: the system, its kernel, and how long it runs. */
export function FootLine({
  system,
  kernel,
  longterm = false,
  up,
  flag = false,
}: {
  system: string;
  kernel?: string;
  longterm?: boolean;
  up?: string;
  /** For a machine that has not stopped for a long time. */
  flag?: boolean;
}) {
  return (
    <View
      accessible
      accessibilityLabel={spoken(system, kernel, longterm && 'long term support', up, flag && 'a flag for 100 days')}
      style={styles.foot}
    >
      <SystemMark system={system} />
      <Text color="textQuiet">{system}</Text>
      {kernel ? <Text color="textFaint">{kernel}</Text> : null}
      {longterm ? <LongtermMark /> : null}
      <View style={styles.grow} />
      {flag ? <Icon name="flag" size={14} color="accent" /> : null}
      {up ? <Text color="textQuiet">{up}</Text> : null}
    </View>
  );
}

/** A plain fact. With an arrow it opens the thing it names. */
export function FactRow({
  name,
  value,
  second,
  sign,
  longterm = false,
  selected,
  onPress,
  onLongPress,
}: {
  name: string;
  value: string;
  second?: string;
  /** Colours the value. */
  sign?: Exclude<Severity, 'info'>;
  longterm?: boolean;
  /** See `RowFrame`. */
  selected?: boolean;
  onPress?: () => void;
  onLongPress?: () => void;
}) {
  // With large system text the name may take one more line, not a cut end.
  const large = useWindowDimensions().fontScale > 1.15;
  return (
    <RowFrame
      label={spoken(name, sign, value, longterm && 'long term support', second)}
      selected={selected}
      onPress={onPress}
      onLongPress={onLongPress}
      style={styles.fact}
    >
      {/* A name stays whole and a long value wraps. With a second line the name takes what is left. */}
      <View style={second ? styles.grow : styles.factName}>
        <Text kind="paragraph" color="textQuiet" numberOfLines={large ? 2 : 1}>
          {name}
        </Text>
        {second ? (
          <Text kind="secondLine" color="textQuiet">
            {second}
          </Text>
        ) : null}
      </View>
      {longterm ? <LongtermMark /> : null}
      <Text kind="rowName" color={sign ? SIGNS[sign].color : 'text'} style={styles.factValue}>
        {value}
      </Text>
      {onPress ? <Arrow /> : null}
    </RowFrame>
  );
}

const styles = StyleSheet.create({
  // The room above and below shows only where lines that wrapped make a row taller than its least.
  row: { minHeight: 64, flexDirection: 'row', alignItems: 'center', gap: space.mark, paddingHorizontal: space.margin, paddingVertical: 4 },
  words: { flex: 1, gap: 1 },
  nameLine: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  shrink: { flexShrink: 1 },
  keeps: { minWidth: '40%' },
  wraps: { flexShrink: 1, textAlign: 'right' },
  grow: { flex: 1 },
  right: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  values: { alignItems: 'flex-end', gap: 1 },
  signLine: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  noArrow: { width: 10 },
  unseen: { opacity: 0 },
  switchRoom: { width: 44 },
  switch: { position: 'absolute', right: space.margin, top: 0, bottom: 0, width: 44, alignItems: 'flex-end', justifyContent: 'center' },
  tree: { minHeight: 56 },
  this: { position: 'absolute', right: 8, top: 2, bottom: 2, borderRadius: 14 },
  file: { minHeight: 48, paddingHorizontal: space.margin, paddingVertical: 3, justifyContent: 'center', gap: 1 },
  tag: { minHeight: 20, borderRadius: 10, paddingHorizontal: 7, justifyContent: 'center' },
  lts: { minHeight: 16, borderRadius: 5, paddingHorizontal: 4, justifyContent: 'center' },
  container: { minHeight: 56 },
  columns: { flexDirection: 'row', gap: 8 },
  column: { width: 76, alignItems: 'stretch', height: 41 },
  toRight: { textAlign: 'right' },
  thinPlace: { height: 10, marginTop: 6 },
  thin: { height: 4, borderRadius: 2 },
  waitingMark: { width: 40, height: 40, borderRadius: 12 },
  waiting: { flex: 1, gap: 8 },
  event: { minHeight: 60, paddingVertical: 8 },
  // With large system text a note or a link goes below the title, which stays whole.
  section: { minHeight: 48, flexDirection: 'row', flexWrap: 'wrap', alignContent: 'center', alignItems: 'center', paddingHorizontal: space.margin, columnGap: 8 },
  sectionTitle: { flexGrow: 1, flexShrink: 1 },
  link: { minHeight: 48, flexDirection: 'row', alignItems: 'center', gap: 6 },
  place: { paddingBottom: 4 },
  placeLine: { minHeight: 48, flexDirection: 'row', alignItems: 'center', gap: 8, paddingLeft: space.margin, paddingRight: 4 },
  eye: { width: 48, height: 48, alignItems: 'center', justifyContent: 'center' },
  eyeCircle: { width: 40, height: 40, borderRadius: 20, alignItems: 'center', justifyContent: 'center' },
  addresses: { paddingHorizontal: space.margin, paddingBottom: 8 },
  foot: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', columnGap: 8, paddingHorizontal: space.margin },
  fact: { minHeight: 44, gap: 6 },
  factName: { flexGrow: 1, maxWidth: '60%' },
  factValue: { flexShrink: 1, textAlign: 'right', marginLeft: 'auto' },
});
