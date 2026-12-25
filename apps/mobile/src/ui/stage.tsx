// The number of a page and what stands beside it, above the graph.
import type { ReactNode } from 'react';
import { Pressable, StyleSheet, useWindowDimensions, View } from 'react-native';

import { Arrow, Icon } from './icon.tsx';
import { SIGNS } from './rows.tsx';
import { Text } from './text.tsx';
import { LAYERS, space, useTheme, type Color } from './theme.ts';

/** Which line of the graph a word belongs to. */
function LineKey({ color }: { color: Color }) {
  const theme = useTheme();
  return <View style={[styles.lineKey, { backgroundColor: theme[color] }]} />;
}

/** The groups of a page above its sheet: the number with its graph, and what is so now. */
export function Groups({ children }: { children: ReactNode }) {
  return <View style={styles.groupsOfPage}>{children}</View>;
}

/**
 * The one large number of a screen. The name with its chevron opens the page of this measurement.
 * The children stand at the right: a figure, or names with their values.
 */
export function Headline({
  name,
  value,
  unit,
  below,
  old = false,
  alert,
  keys = false,
  onPress,
  children,
}: {
  /** None where the top bar already says it. */
  name?: string;
  value: string;
  /** Such as "GB" or "MB/s down". */
  unit?: string;
  below?: string;
  /** From before the connection was lost. */
  old?: boolean;
  alert?: 'warning' | 'critical';
  /** Two lines in the graph: short lines behind the words say which is which. */
  keys?: boolean;
  onPress?: () => void;
  children?: ReactNode;
}) {
  const color: Color = old ? 'textQuiet' : alert ? SIGNS[alert].color : 'text';
  const label = [name, value, unit, alert, below, old && 'from before the connection was lost'].filter(Boolean).join(', ');
  const left = (
    <>
      {name ? (
        <View style={styles.title}>
          <Text kind="headlineName" color="textQuiet">
            {name}
          </Text>
          {onPress ? <Arrow size={16} /> : null}
        </View>
      ) : null}
      <View style={styles.number}>
        {alert ? (
          <View style={styles.sign}>
            <Icon name={SIGNS[alert].icon} size={32} color={SIGNS[alert].color} />
          </View>
        ) : null}
        <Text kind="number" color={color} numberOfLines={1} adjustsFontSizeToFit style={styles.shrink}>
          {value}
        </Text>
        {unit ? (
          // The line stands at the middle of the word, not at its foot.
          <View style={styles.unitAndKey}>
            <Text kind="section" color="textQuiet">
              {unit}
            </Text>
            {keys ? <LineKey color="accent" /> : null}
          </View>
        ) : null}
      </View>
      {below ? (
        <View style={styles.below}>
          <Text color={old ? 'textFaint' : 'textQuiet'} numberOfLines={2} style={styles.shrink}>
            {below}
          </Text>
          {keys ? <LineKey color="accentSecond" /> : null}
        </View>
      ) : null}
    </>
  );
  return (
    <View style={styles.headline}>
      {onPress ? (
        <Pressable accessibilityRole="button" accessibilityLabel={label} onPress={onPress} style={styles.left}>
          {left}
        </Pressable>
      ) : (
        <View accessible accessibilityLabel={label} style={styles.left}>
          {left}
        </View>
      )}
      {children ? <View style={styles.side}>{children}</View> : null}
    </View>
  );
}

/** A second figure at the right of a headline, on the same line as the large number. */
export function Figure({ name, value, unit, start = false }: { name: string; value: string; unit?: string; /** At the left, on a sheet. */ start?: boolean }) {
  return (
    <View accessible accessibilityLabel={[name, value, unit].filter(Boolean).join(' ')} style={start ? undefined : styles.figure}>
      <Text color="textQuiet" style={styles.figureName}>
        {name}
      </Text>
      <View style={styles.figureRow}>
        <Text kind="figure">{value}</Text>
        {unit ? (
          <Text color="textQuiet" style={styles.unit}>
            {unit}
          </Text>
        ) : null}
      </View>
    </View>
  );
}

/** At the right of a headline without a name, one to three of them. */
export function SmallFigure({ value, label }: { value: string; label: string }) {
  return (
    <View accessible accessibilityLabel={`${label} ${value}`} style={styles.smallFigure}>
      <Text kind="rowValue">{value}</Text>
      <Text kind="secondLine" color="textQuiet">
        {label}
      </Text>
    </View>
  );
}

/** Parts of a whole beside their graph, in the order of the layers, five at most and the rest. */
export function Legend({ parts, rest }: { parts: readonly { name: string; value: string }[]; rest?: { name: string; value: string } }) {
  const theme = useTheme();
  const rows = parts.slice(0, 5).map((part, index) => ({ ...part, color: theme[LAYERS[index]!] }));
  if (rest) rows.push({ ...rest, color: theme.layerRest });
  return (
    <View style={styles.legend}>
      {rows.map(({ name, value, color }) => (
        <View key={name} accessible accessibilityLabel={`${name} ${value}`} style={styles.legendRow}>
          <View style={[styles.key, { backgroundColor: color }]} />
          <Text kind="small" color="textQuiet" numberOfLines={1} style={styles.grow}>
            {name}
          </Text>
          <Text kind="smallMedium">{value}</Text>
        </View>
      ))}
    </View>
  );
}

/** Up to four names with their values below one caption: the disks, the network, the card. */
export function NamesAndValues({
  caption,
  rows,
}: {
  caption: string;
  rows: readonly { name: string; value: string; warning?: boolean }[];
}) {
  return (
    <View style={styles.names}>
      <Text color="textQuiet" numberOfLines={1} style={styles.caption}>
        {caption}
      </Text>
      {rows.map(({ name, value, warning }) => (
        <View key={name} accessible accessibilityLabel={[name, value, warning && 'warning'].filter(Boolean).join(' ')} style={styles.nameRow}>
          <Text kind="secondLine" color="textQuiet" numberOfLines={1} style={styles.grow}>
            {name}
          </Text>
          {warning ? <Icon name="warning" size={14} color="warning" /> : null}
          <Text kind="secondLineMedium" color={warning ? 'warning' : 'text'}>
            {value}
          </Text>
        </View>
      ))}
    </View>
  );
}

const GROUPS = [
  { key: 'atLimit', name: 'At the limit', limits: '90% and more', color: 'layer1' },
  { key: 'busy', name: 'Busy', limits: '50 to 90%', color: 'layer3' },
  { key: 'some', name: 'Some work', limits: '10 to 50%', color: 'layer5' },
  { key: 'idle', name: 'Idle', limits: 'below 10%', color: 'track' },
] as const;

/** How the load lies on the threads, for 2 threads or for 256. */
export function Threads({ atLimit, busy, some, idle }: Record<(typeof GROUPS)[number]['key'], number>) {
  const theme = useTheme();
  const counts = { atLimit, busy, some, idle };
  const { width, fontScale } = useWindowDimensions();
  // Four in a row where their words fit, else two and two.
  const two = (width - 2 * space.margin) / 4 < 92 * fontScale;
  const present = GROUPS.filter(({ key }) => counts[key] > 0);
  return (
    <View
      accessible
      accessibilityLabel={`Threads: ${GROUPS.map(({ key, name }) => `${counts[key]} ${name.toLowerCase()}`).join(', ')}`}
      style={styles.threads}
    >
      <View style={styles.bar}>
        {present.map(({ key, color }, index) => (
          <View
            key={key}
            style={{
              flex: counts[key],
              height: 10,
              backgroundColor: theme[color],
              borderTopLeftRadius: index === 0 ? 5 : 1.5,
              borderBottomLeftRadius: index === 0 ? 5 : 1.5,
              borderTopRightRadius: index === present.length - 1 ? 5 : 1.5,
              borderBottomRightRadius: index === present.length - 1 ? 5 : 1.5,
            }}
          />
        ))}
      </View>
      <View style={[styles.groups, two && styles.wrapped]}>
        {GROUPS.map(({ key, name, limits, color }) => (
          <View key={key} style={two ? styles.half : styles.grow}>
            <View style={styles.caption2}>
              <View style={[styles.key, { backgroundColor: theme[color] }]} />
              <Text kind="secondLine" color="textQuiet" numberOfLines={1} style={styles.shrink}>
                {name}
              </Text>
            </View>
            {/* A number that is zero steps back. */}
            <Text kind="figure" color={counts[key] ? 'text' : 'textFaint'} numberOfLines={1}>
              {counts[key]}
            </Text>
            <Text kind="small" color="textFaint" numberOfLines={1}>
              {limits}
            </Text>
          </View>
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  grow: { flex: 1 },
  shrink: { flexShrink: 1 },
  groupsOfPage: { gap: space.stage, paddingBottom: space.stage },
  // What stands at the right goes below the number when there is no room beside it.
  headline: { flexDirection: 'row', flexWrap: 'wrap', gap: space.margin, paddingTop: 12, paddingBottom: 6, paddingHorizontal: space.margin },
  left: { flexGrow: 1 },
  side: { flexDirection: 'row', flexWrap: 'wrap', justifyContent: 'flex-end', gap: space.margin, marginLeft: 'auto' },
  title: { flexDirection: 'row', alignItems: 'center', gap: 7 },
  number: { flexDirection: 'row', alignItems: 'baseline', gap: 6 },
  sign: { alignSelf: 'center' },
  unitAndKey: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  below: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  lineKey: { alignSelf: 'center', width: 14, height: 3, borderRadius: 1.5 },
  figure: { alignItems: 'flex-end' },
  figureName: { minHeight: 22 },
  figureRow: { minHeight: 56, flexDirection: 'row', alignItems: 'flex-end', gap: 4, paddingBottom: 10 },
  unit: { paddingBottom: 3 },
  smallFigure: { alignItems: 'flex-end', paddingTop: 9 },
  legend: { width: 116 },
  legendRow: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  key: { width: 10, height: 10, borderRadius: 3 },
  names: { width: 148 },
  caption: { minHeight: 22 },
  nameRow: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  threads: { gap: 12, paddingTop: 2, paddingBottom: 6, paddingHorizontal: space.margin },
  bar: { flexDirection: 'row', gap: 2 },
  groups: { flexDirection: 'row', gap: 8 },
  wrapped: { flexWrap: 'wrap', rowGap: space.margin },
  half: { flexBasis: '45%', flexGrow: 1 },
  caption2: { flexDirection: 'row', alignItems: 'center', gap: 6 },
});
