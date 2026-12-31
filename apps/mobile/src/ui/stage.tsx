// The number of a page and what stands beside it, above the graph.
import { use, type ReactNode } from 'react';
import { Pressable, StyleSheet, useWindowDimensions, View } from 'react-native';

import { Stage } from './fold.tsx';
import { Arrow, Icon, type IconName } from './icon.tsx';
import { PaneWidth, useRoom } from './panes.ts';
import { SIGNS } from './rows.tsx';
import { Text } from './text.tsx';
import { LAYERS, space, useTheme, type Color } from './theme.ts';

/**
 * What stands beside a number never goes below it, and no text there grows past this, so that the
 * stage keeps one height whatever the values, units and names are.
 */
const MOST = 1.5;

/** How wide a list beside the number may be, and whether the two have to move together. */
function useBeside() {
  const width = useRoom();
  const pane = use(PaneWidth);
  const { fontScale } = useWindowDimensions();
  const content = width - 2 * space.margin;
  const wide = Math.min(148, Math.round(content * 0.4));
  // No room left of it for a number with "MB/s down" behind it in one line.
  // A page of an unfolded phone is 376 wide, and the design has one line there.
  const tight = content - space.margin - wide < (pane === null ? 200 : 188) * Math.min(fontScale, 1.3);
  return { wide, tight, scale: Math.min(fontScale, MOST) };
}

/** Which line of the graph a word belongs to. */
function LineKey({ color }: { color: Color }) {
  const theme = useTheme();
  return <View style={[styles.lineKey, { backgroundColor: theme[color] }]} />;
}

/** Height of a stage with a name, so that nothing moves when another measurement is chosen. */
const NAMED = 26;
const NAMED_TEXT = 98;
/** Of the line of small values. */
const VITALS = 28;

export type Vital = {
  icon: IconName;
  value: string;
  /** What it is of, such as `of 95`. */
  of?: string;
  sign?: 'warning' | 'critical';
  /** For TalkBack, such as `Temperature`. */
  label: string;
};

const spokenVital = ({ label, value, of, sign }: Vital) => [label, value, of, sign].filter(Boolean).join(' ');

/** Small values below a large one, such as how hot the processor is. What does not fit is left out. */
function Vitals({ vitals, old, scale }: { vitals: readonly Vital[]; old: boolean; scale: number }) {
  return (
    <View style={[styles.vitals, { height: VITALS * scale }]} importantForAccessibility="no-hide-descendants">
      {vitals.map(({ icon, value, of, sign, label }) => {
        const color: Color = old ? 'textFaint' : sign ? SIGNS[sign].color : 'text';
        return (
          <View key={label} style={[styles.vital, { height: VITALS * scale }]}>
            <Icon name={icon} size={16} color={!old && sign ? SIGNS[sign].color : 'textQuiet'} />
            <Text kind="textStrong" color={color} numberOfLines={1} maxFontSizeMultiplier={MOST}>
              {value}
            </Text>
            {of ? (
              <Text color={old ? 'textFaint' : 'textQuiet'} numberOfLines={1} maxFontSizeMultiplier={MOST}>
                {of}
              </Text>
            ) : null}
          </View>
        );
      })}
    </View>
  );
}

/** The stage of a page with graphs: each with its number. */
export function Groups({ children }: { children: ReactNode }) {
  return (
    <Stage>
      <View style={styles.groupsOfPage}>{children}</View>
    </Stage>
  );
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
  vitals = [],
  old = false,
  alert,
  keys = false,
  onPress,
  children,
  lines: most,
}: {
  /** None where the top bar already says it. */
  name?: string;
  value: string;
  /** Such as "GB" or "MB/s down". */
  unit?: string;
  below?: string;
  /** In the place of `below`, over the whole width. */
  vitals?: readonly Vital[];
  /** From before the connection was lost. */
  old?: boolean;
  alert?: 'warning' | 'critical';
  /** Two lines in the graph: short lines behind the words say which is which. */
  keys?: boolean;
  onPress?: () => void;
  children?: ReactNode;
  /**
   * Of `below`. One where something stands beside the number, also while that is not read yet, so
   * that nothing moves. Two for what never changes, such as the name of a processor.
   */
  lines?: 1 | 2;
}) {
  const { tight, scale } = useBeside();
  // Not as a default above: the React Compiler leaves such a component out.
  const lines = most ?? (children === undefined ? 2 : 1);
  // "MB/s" above "down" takes the width of one word.
  const two = tight && unit !== undefined && unit.includes('/s ');
  const color: Color = old ? 'textQuiet' : alert ? SIGNS[alert].color : 'text';
  const hasVitals = vitals.length > 0;
  const label = [name, value, unit, alert, ...(hasVitals ? vitals.map(spokenVital) : [below]), old && 'from before the connection was lost'].filter(Boolean).join(', ');
  const left = (
    <>
      {name ? (
        <View style={styles.title}>
          <Text kind="headlineName" color="textQuiet" numberOfLines={1} adjustsFontSizeToFit maxFontSizeMultiplier={MOST} style={styles.shrink}>
            {name}
          </Text>
          {onPress ? <Arrow size={16} /> : null}
        </View>
      ) : null}
      <View style={[styles.number, two && styles.centred]}>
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
            <Text kind={two ? 'textStrong' : 'section'} color="textQuiet" numberOfLines={two ? 2 : 1} maxFontSizeMultiplier={MOST}>
              {two ? unit.replace(' ', '\n') : unit}
            </Text>
            {keys ? <LineKey color="accent" /> : null}
          </View>
        ) : null}
      </View>
      {below && !hasVitals ? (
        <View style={styles.below}>
          <Text
            color={old ? 'textFaint' : 'textQuiet'}
            numberOfLines={lines}
            adjustsFontSizeToFit={lines === 1}
            minimumFontScale={0.75}
            maxFontSizeMultiplier={MOST}
            style={styles.shrink}
          >
            {below}
          </Text>
          {keys ? <LineKey color="accentSecond" /> : null}
        </View>
      ) : null}
    </>
  );
  // With a name, as high as the highest list beside it can be: a legend of six rows.
  const whole = NAMED + Math.round(NAMED_TEXT * scale);
  const least = name && children !== undefined && (below || hasVitals) ? { minHeight: whole - (hasVitals ? VITALS * scale : 0) } : null;
  const row = (
    <View style={[styles.headline, least]}>
      {onPress ? (
        <Pressable accessibilityRole="button" accessibilityLabel={label} onPress={onPress} style={styles.left}>
          {left}
        </Pressable>
      ) : (
        <View accessible accessibilityLabel={label} style={styles.left}>
          {left}
        </View>
      )}
      {children ? <View style={[styles.side, tight && styles.near]}>{children}</View> : null}
    </View>
  );
  if (!hasVitals) return row;
  return (
    <View>
      {row}
      <Vitals vitals={vitals} old={old} scale={scale} />
    </View>
  );
}

/** A second figure at the right of a headline, on the same line as the large number. */
export function Figure({ name, value, unit, start = false }: { name: string; value: string; unit?: string; /** At the left, on a sheet. */ start?: boolean }) {
  const { tight } = useBeside();
  // Beside a number on a narrow screen, the unit stands below the value and not after it.
  const under = tight && !start;
  return (
    <View accessible accessibilityLabel={[name, value, unit].filter(Boolean).join(' ')} style={start ? undefined : styles.figure}>
      <Text color="textQuiet" numberOfLines={start ? undefined : 1} maxFontSizeMultiplier={MOST} style={styles.figureName}>
        {name}
      </Text>
      <View style={under ? styles.figure : styles.figureRow}>
        <Text kind="figure">{value}</Text>
        {unit ? (
          <Text color="textQuiet" maxFontSizeMultiplier={MOST} style={under ? undefined : styles.unit}>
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
      <Text kind="rowValue" numberOfLines={1} maxFontSizeMultiplier={MOST}>
        {value}
      </Text>
      <Text kind="secondLine" color="textQuiet" numberOfLines={2} maxFontSizeMultiplier={MOST} style={styles.labelRight}>
        {label}
      </Text>
    </View>
  );
}

/** Parts of a whole beside their graph, in the order of the layers, five at most and the rest. */
export function Legend({ parts, rest }: { parts: readonly { name: string; value: string }[]; rest?: { name: string; value: string } }) {
  const theme = useTheme();
  const { wide } = useBeside();
  const rows = parts.slice(0, 5).map((part, index) => ({ ...part, color: theme[LAYERS[index]!] }));
  if (rest) rows.push({ ...rest, color: theme.layerRest });
  return (
    <View style={{ width: wide }}>
      {rows.map(({ name, value, color }) => (
        <View key={name} accessible accessibilityLabel={`${name} ${value}`} style={styles.legendRow}>
          <View style={[styles.key, { backgroundColor: color }]} />
          <Text kind="small" color="textQuiet" numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={MOST} style={styles.grow}>
            {name}
          </Text>
          <Text kind="smallMedium" numberOfLines={1} maxFontSizeMultiplier={MOST}>
            {value}
          </Text>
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
  rows: readonly { name: string; value: string; sign?: 'warning' | 'critical' }[];
}) {
  const { wide } = useBeside();
  return (
    <View style={{ width: wide }}>
      {/* Two lines where the memory of a graphics card does not fit in one. */}
      <Text color="textQuiet" numberOfLines={2} maxFontSizeMultiplier={MOST} style={styles.caption}>
        {caption}
      </Text>
      {rows.map(({ name, value, sign }) => (
        <View key={name} accessible accessibilityLabel={[name, value, sign].filter(Boolean).join(' ')} style={styles.nameRow}>
          <Text kind="secondLine" color="textQuiet" numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={MOST} style={styles.grow}>
            {name}
          </Text>
          {sign ? <Icon name={SIGNS[sign].icon} size={14} color={SIGNS[sign].color} /> : null}
          <Text kind="secondLineMedium" color={sign ? SIGNS[sign].color : 'text'} numberOfLines={1} maxFontSizeMultiplier={MOST}>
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
  const width = useRoom();
  const { fontScale } = useWindowDimensions();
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
  headline: { flexDirection: 'row', gap: space.margin, paddingTop: 12, paddingBottom: 6, paddingHorizontal: space.margin },
  left: { flex: 1 },
  // One that does not fit wraps to a line that is cut off.
  vitals: { flexDirection: 'row', flexWrap: 'wrap', columnGap: 12, overflow: 'hidden', paddingHorizontal: space.margin },
  vital: { flexDirection: 'row', alignItems: 'center', gap: 4, paddingBottom: 6 },
  side: { flexDirection: 'row', justifyContent: 'flex-end', gap: space.margin, maxWidth: '58%' },
  // Three figures stand closer on a narrow screen.
  near: { gap: 10 },
  title: { flexDirection: 'row', alignItems: 'center', gap: 7 },
  number: { flexDirection: 'row', alignItems: 'baseline', gap: 6 },
  sign: { alignSelf: 'center' },
  unitAndKey: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  // With a unit of two lines. Aligned by baselines, they would make the row higher.
  centred: { alignItems: 'center' },
  below: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  lineKey: { alignSelf: 'center', width: 14, height: 3, borderRadius: 1.5 },
  figure: { alignItems: 'flex-end' },
  figureName: { minHeight: 22 },
  figureRow: { minHeight: 56, flexDirection: 'row', alignItems: 'flex-end', gap: 4, paddingBottom: 10 },
  unit: { paddingBottom: 3 },
  smallFigure: { flexShrink: 1, alignItems: 'flex-end', paddingTop: 9 },
  labelRight: { textAlign: 'right' },
  legendRow: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  key: { width: 10, height: 10, borderRadius: 3 },
  caption: { minHeight: 22 },
  nameRow: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  threads: { gap: 12, paddingTop: 2, paddingBottom: 6, paddingHorizontal: space.margin },
  bar: { flexDirection: 'row', gap: 2 },
  groups: { flexDirection: 'row', gap: 8 },
  wrapped: { flexWrap: 'wrap', rowGap: space.margin },
  half: { flexBasis: '45%', flexGrow: 1 },
  caption2: { flexDirection: 'row', alignItems: 'center', gap: 6 },
});
