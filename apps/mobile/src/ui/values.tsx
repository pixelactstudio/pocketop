// Shares, columns and facts: things with a limit or a size, and values side by side.
import { StyleSheet, View } from 'react-native';
import type { Fallback } from '@pocketop/client/kinds.ts';

import { Arrow, Icon } from './icon.tsx';
import { Mark } from './mark.tsx';
import { RowFrame, SIGNS, Words } from './rows.tsx';
import { Text } from './text.tsx';
import { LAYERS, space, useTheme, type Color } from './theme.ts';

const within = (share: number) => `${Math.min(1, Math.max(0, share)) * 100}%` as const;

/** A share on its track. A bar of shares is 10 high at most. */
export function Bar({
  share,
  color = 'accent',
  height = 6,
  mark,
}: {
  share: number;
  color?: Color;
  height?: number;
  /** An upright line across the bar, such as a limit, at 0 to 1. */
  mark?: number;
}) {
  const theme = useTheme();
  const round = { height, borderRadius: height / 2 };
  return (
    <View>
      <View style={[round, styles.track, { backgroundColor: theme.track }]}>
        <View style={[round, { width: within(share), backgroundColor: theme[color] }]} />
      </View>
      {mark === undefined ? null : (
        <View style={[styles.mark, { left: within(mark), height: height + 8, backgroundColor: theme.chosen }]} />
      )}
    </View>
  );
}

/** Parts of a whole side by side on one track, in the colours of the layers. */
export function PartsBar({ parts, whole }: { parts: readonly number[]; whole: number }) {
  const theme = useTheme();
  const rest = Math.max(0, whole - parts.reduce((sum, part) => sum + part, 0));
  return (
    <View importantForAccessibility="no-hide-descendants" style={styles.parts}>
      {parts.map((part, index) => (
        <View key={index} style={[styles.part, { flex: part, backgroundColor: theme[LAYERS[Math.min(index, 5)]!] }]} />
      ))}
      <View style={[styles.part, { flex: rest, backgroundColor: theme.track }]} />
    </View>
  );
}

/** Something with a limit or a size: a disk, a sensor, a rule, swap. */
export function BarRow({
  title,
  value,
  share,
  color,
  sign,
  swatch,
  beside,
  note,
  note2,
  mark,
  markSays,
  onPress,
}: {
  title: string;
  value: string;
  /** 0 to 1. */
  share: number;
  /** See `Bar`. */
  mark?: number;
  /** What the mark stands for, for TalkBack. */
  markSays?: string;
  /** Accent, or the colour of the state, or of the layer. */
  color?: Color;
  sign?: 'warning' | 'critical';
  /** The colour of its part in a graph above. */
  swatch?: Color;
  /** Short words right after the name, in place of a note. */
  beside?: string;
  /** Below the bar, when there is room. */
  note?: string;
  note2?: string;
  onPress?: () => void;
}) {
  const theme = useTheme();
  return (
    <RowFrame
      label={[title, sign, value, beside, note, note2, markSays].filter(Boolean).join(', ')}
      onPress={onPress}
      style={styles.barRow}
    >
      <View style={styles.line}>
        <View style={styles.left}>
          {swatch ? <View style={[styles.swatch, { backgroundColor: theme[swatch] }]} /> : null}
          {sign ? <Icon name={SIGNS[sign].icon} size={16} color={SIGNS[sign].color} /> : null}
          <Text kind="rowName" numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
            {title}
          </Text>
          {beside ? (
            <Text kind="secondLine" color="textQuiet" numberOfLines={1} ellipsizeMode="middle" style={styles.grow}>
              {beside}
            </Text>
          ) : null}
        </View>
        <View style={styles.right}>
          <Text kind="rowValue">{value}</Text>
          {onPress ? <Arrow /> : null}
        </View>
      </View>
      <View style={styles.barPlace}>
        <Bar share={share} mark={mark} color={color ?? (sign === 'critical' ? 'critical' : sign === 'warning' ? 'warningFill' : 'accent')} />
      </View>
      {note || note2 ? (
        <View style={styles.notes}>
          <Text kind="secondLine" color="textQuiet" numberOfLines={1} ellipsizeMode="middle" style={styles.note}>
            {note}
          </Text>
          {note2 ? (
            <Text kind="secondLine" color="textQuiet" style={styles.note2}>
              {note2}
            </Text>
          ) : null}
        </View>
      ) : null}
    </RowFrame>
  );
}

/** A program and how much it has of something. */
export function ShareRow({
  name,
  inside,
  kind,
  title = name,
  part,
  value,
  share,
  color = 'accent',
  arrow = true,
  onPress,
}: {
  name: string;
  /** See `Mark`. */
  inside?: string | null;
  kind?: Fallback;
  title?: string;
  /** Such as "36%". */
  part?: string;
  value: string;
  share: number;
  /** Of its layer in the graph. */
  color?: Color;
  /** Without one the value stands at the edge, as in a list to choose from. */
  arrow?: boolean;
  onPress?: () => void;
}) {
  const theme = useTheme();
  return (
    <RowFrame label={[title, value, part].filter(Boolean).join(', ')} onPress={onPress}>
      <Mark name={name} inside={inside} kind={kind} />
      <View style={styles.share}>
        <View style={styles.line}>
          <View style={styles.left}>
            <Text kind="rowName" numberOfLines={1} ellipsizeMode="middle" style={styles.shrink}>
              {title}
            </Text>
            {part ? (
              <Text kind="secondLine" color="textQuiet" numberOfLines={1}>
                {part}
              </Text>
            ) : null}
          </View>
          <View style={styles.right}>
            <Text kind="rowValue">{value}</Text>
            {arrow ? onPress ? <Arrow /> : <View style={styles.noArrow} /> : null}
          </View>
        </View>
        {/* No track: the rows are compared with each other, not with a whole. */}
        <View style={styles.barPlace}>
          <View style={[styles.shareBar, { width: within(share), backgroundColor: theme[color] }]} />
        </View>
      </View>
    </RowFrame>
  );
}

/** Two values of the same kind side by side: down and up, read and written. */
export function TwoValuesRow({
  name,
  inside,
  kind,
  title,
  lines,
  second,
  secondLines,
  first,
  last,
  columns = ['down', 'up'],
  onPress,
}: {
  /** Of the program, for its mark. None for an address or a port. */
  name?: string;
  /** See `Mark`. */
  inside?: string | null;
  kind?: Fallback;
  title: string;
  /** Of the title. */
  lines?: number;
  second?: string;
  secondLines?: number;
  first: string;
  last: string;
  /** What the two are, for TalkBack. */
  columns?: readonly [string, string];
  onPress?: () => void;
}) {
  return (
    <RowFrame
      label={[title, second, `${columns[0]} ${first}`, `${columns[1]} ${last}`].filter(Boolean).join(', ')}
      onPress={onPress}
      style={name ? undefined : styles.plain}
    >
      {name ? <Mark name={name} inside={inside} kind={kind} /> : null}
      <Words title={title} lines={lines} second={second} secondLines={secondLines} />
      <View style={styles.right}>
        <View style={styles.two}>
          {[first, last].map((value, column) => (
            <Text key={column} kind="rowValue" numberOfLines={1} style={styles.column}>
              {value}
            </Text>
          ))}
        </View>
        {onPress ? <Arrow /> : <View style={styles.noArrow} />}
      </View>
    </RowFrame>
  );
}

/** Above rows with two values. The short lines are the colours of the graph above, if one is above. */
export function TitleOfTwoColumns({ title, first, last, keys = true }: { title: string; first: string; last: string; keys?: boolean }) {
  const theme = useTheme();
  return (
    <View style={styles.title}>
      <Text kind="section" accessibilityRole="header" numberOfLines={1} style={styles.grow}>
        {title}
      </Text>
      {(
        [
          [first, theme.accent],
          [last, theme.accentSecond],
        ] as const
      ).map(([name, color]) => (
        <View key={name} style={styles.columnTitle}>
          {keys ? <View style={[styles.shortLine, { backgroundColor: color }]} /> : null}
          {/* The column is as wide as the values below, which larger text would not fit into. */}
          <Text color="textQuiet" maxFontSizeMultiplier={1.2}>
            {name}
          </Text>
        </View>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  shareBar: { height: 6, minWidth: 6, borderRadius: 3 },
  track: { overflow: 'hidden' },
  mark: { position: 'absolute', top: -4, width: 2, marginLeft: -1, borderRadius: 1 },
  parts: { flexDirection: 'row', gap: 2, height: 10, borderRadius: 5, overflow: 'hidden', marginHorizontal: space.margin },
  part: { borderRadius: 1.5 },
  barRow: { flexDirection: 'column', alignItems: 'stretch', gap: 7, paddingVertical: 10 },
  line: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  left: { flex: 1, flexDirection: 'row', alignItems: 'center', gap: 8 },
  right: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  swatch: { width: 10, height: 10, borderRadius: 3 },
  shrink: { flexShrink: 1 },
  grow: { flex: 1 },
  barPlace: { height: 10 },
  // Where both do not fit side by side, the second goes to a line of its own.
  notes: { flexDirection: 'row', flexWrap: 'wrap', columnGap: space.mark },
  note: { flexGrow: 1, flexShrink: 1 },
  note2: { marginLeft: 'auto' },
  share: { flex: 1, gap: 7 },
  plain: { minHeight: 56 },
  two: { flexDirection: 'row', gap: 4 },
  column: { width: 84, textAlign: 'right' },
  noArrow: { width: 10 },
  title: { minHeight: 48, flexDirection: 'row', alignItems: 'center', gap: 4, paddingLeft: space.margin, paddingRight: 32 },
  columnTitle: { width: 84, flexDirection: 'row', alignItems: 'center', justifyContent: 'flex-end', gap: 5 },
  shortLine: { width: 12, height: 3, borderRadius: 1.5 },
});
