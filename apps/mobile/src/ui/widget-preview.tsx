// The widget as it will be on the home screen, with the values of the last reading. Its sizes are those
// that modules/pocketop-phone draws.
import { StyleSheet, View } from 'react-native';
import Svg, { Path } from 'react-native-svg';

import { when } from '@/lib/format';
import type { WidgetValue } from '@/lib/widgets';
import { useSettings } from '@/settings';

import { Fade } from './graphs/frame.tsx';
import { paths, usualStep } from './graphs/path.ts';
import { Icon } from './icon.tsx';
import { Text } from './text.tsx';
import { LAYERS, radius, useTheme } from './theme.ts';

const DAY = 86_400_000;
const HIGH = 192;

export function WidgetPreview({
  kind,
  title,
  name,
  value,
  time,
  now,
  width,
}: {
  /** One machine and the battery are squares, one graph is twice as wide. */
  kind: 'machine' | 'graph' | 'battery';
  /** Of the graph, such as `Memory`. */
  title: string;
  name: string;
  value: WidgetValue | null | undefined;
  /** Of the last reading. */
  time: number | undefined;
  now: number;
  /** Room for it. */
  width: number;
}) {
  const theme = useTheme();
  const { every } = useSettings();
  const wide = Math.min(width, kind === 'graph' ? 380 : 186);
  // As in the widgets: two readings in a row did not happen. Never when only the open app reads.
  const old = every > 0 && time !== undefined && now - time > (2 * every + 15) * 60_000;
  const words = old ? 'textQuiet' : 'text';
  const read = time === undefined ? 'Not read yet' : when(time, now);
  const isPercent = value?.unit === '%';
  const number = value ? (isPercent ? `${value.number}%` : value.number) : '–';
  const unit = isPercent ? '' : (value?.unit ?? '');
  const beside = kind === 'graph' ? (value?.beside ?? '') : '';
  const curves = value?.curves ?? [];
  const two = curves.length === 2 && !old;
  const graph = kind === 'graph' ? 96 : kind === 'machine' ? 88 : 70;
  /** `MB/s down`: the last word has the colour of its curve. */
  const tinted = (text: string, color: 'accent' | 'accentSecond') => {
    const cut = text.lastIndexOf(' ') + 1;
    if (!two || cut === 0) return text;
    return (
      <>
        {text.slice(0, cut)}
        <Text kind="section" color={color}>
          {text.slice(cut)}
        </Text>
      </>
    );
  };

  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={[`The widget: ${title}, ${name}`, `${number} ${unit}`, value?.beside, read].filter(Boolean).join(', ')}
      style={[styles.widget, { width: wide, backgroundColor: theme.sheet }]}
    >
      {value ? <Curves value={value} old={old} battery={kind === 'battery'} now={now} width={wide} height={graph} /> : null}
      <View style={styles.head}>
        {kind === 'battery' ? (
          <Icon name={value?.charging && !old ? 'charging' : 'battery'} size={22} color={value?.charging && !old ? 'charging' : words} />
        ) : null}
        <Text kind="section" color={words} numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.shrink}>
          {kind === 'graph' ? title : name}
        </Text>
        {kind === 'battery' ? null : (
          <Text kind="headlineName" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.shrink}>
            {kind === 'graph' ? name : 'CPU'}
          </Text>
        )}
        <View style={styles.time}>
          {old ? (
            <View style={styles.away}>
              <Icon name="offline" size={16} color="textQuiet" />
            </View>
          ) : null}
          <Text color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3}>
            {read}
          </Text>
          {time === undefined ? null : <Icon name="again" size={14} color="textQuiet" />}
        </View>
      </View>
      <View style={[styles.numbers, kind !== 'graph' && styles.lower]}>
        <Text kind="number" color={words} numberOfLines={1} style={styles.number}>
          {number}
        </Text>
        {unit ? (
          <Text kind="section" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.shrink}>
            {tinted(unit, 'accent')}
          </Text>
        ) : null}
        {beside ? (
          <Text kind="section" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.beside}>
            {tinted(beside, 'accentSecond')}
          </Text>
        ) : null}
      </View>
      {kind === 'battery' && value ? (
        <Text kind="alertLine" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.second}>
          {old ? 'Not reachable' : value.beside}
        </Text>
      ) : null}
    </View>
  );
}

/** The last 24 hours at the foot of the widget. */
function Curves({
  value,
  old,
  battery,
  now,
  width,
  height,
}: {
  value: WidgetValue;
  old: boolean;
  battery: boolean;
  now: number;
  width: number;
  height: number;
}) {
  const theme = useTheme();
  // Where the value 0 stands, and the highest.
  const foot = battery ? height : height - 14;
  const head = battery ? 4 : 8;
  const top = Math.max(1, value.top ?? Math.max(0, ...value.curves.flat().map(([, one]) => one)));
  const drawn = value.curves.map((curve) => {
    const points = curve.filter(([time]) => time >= now - DAY);
    const times = points.map(([time]) => time);
    const xs = times.map((time) => ((time - now + DAY) / DAY) * width);
    const ys = points.map(([, one]) => foot - Math.min(1, Math.max(0, one / top)) * (foot - head));
    // Green where the battery charged.
    const rising = battery
      ? points
          .map(([, one], i) => (i && one > points[i - 1]![1] ? `M${xs[i - 1]} ${ys[i - 1]}L${xs[i]} ${ys[i]}` : ''))
          .join('')
      : '';
    return { ...paths(times, xs, ys, height, usualStep(times) * 2.5), rising };
  });
  const [whole] = value.curves;
  if (whole && value.layers.length > 0 && !old) {
    // The parts of the memory, as in the graph of its page. They stand on the foot.
    const shown = whole.flatMap(([time], i) => (time >= now - DAY ? [i] : []));
    const times = shown.map((i) => whole[i]![0]);
    const xs = times.map((time) => ((time - now + DAY) / DAY) * width);
    const layers = [whole.map(([, one]) => one), ...value.layers].map((tops) =>
      paths(times, xs, shown.map((i) => height - Math.min(1, (tops[i] ?? 0) / top) * (height - head)), height),
    );
    return (
      <Svg width={width} height={height} style={styles.curves}>
        {layers.map(({ area }, i) => (
          <Path key={i} d={area} fill={theme[LAYERS[i === layers.length - 1 ? 5 : i]!]} />
        ))}
        {layers.slice(1).map((layer, i) => (
          <Path key={`line-${i}`} d={layer.line} fill="none" stroke={theme.sheet} strokeWidth={1.5} strokeLinejoin="round" />
        ))}
      </Svg>
    );
  }
  const line = { fill: 'none', strokeWidth: 2.5, strokeLinecap: 'round', strokeLinejoin: 'round' } as const;
  return (
    <Svg width={width} height={height} style={styles.curves}>
      <Fade color={old ? 'old' : 'accent'} />
      {/* The second curve lies below the first, which alone has an area. */}
      {drawn[1] ? <Path {...line} d={drawn[1].line} stroke={theme[old ? 'old' : 'accentSecond']} /> : null}
      {drawn[0] ? (
        <>
          <Path d={drawn[0].area} fill="url(#area)" />
          <Path {...line} d={drawn[0].line} stroke={theme[old ? 'old' : 'accent']} />
          {old ? null : <Path {...line} d={drawn[0].rising} stroke={theme.charging} />}
        </>
      ) : null}
    </Svg>
  );
}

const styles = StyleSheet.create({
  widget: { minHeight: HIGH, borderRadius: radius.sheet, overflow: 'hidden' },
  curves: { position: 'absolute', left: 0, bottom: 0 },
  head: { flexDirection: 'row', alignItems: 'center', gap: 6, paddingTop: 19, paddingLeft: 20, paddingRight: 19 },
  shrink: { flexShrink: 1 },
  time: { flexDirection: 'row', alignItems: 'center', gap: 4, marginLeft: 'auto' },
  away: { marginRight: 2 },
  numbers: { flexDirection: 'row', alignItems: 'baseline', gap: 8, marginTop: -1, paddingLeft: 18, paddingRight: 20 },
  lower: { marginTop: 3 },
  number: { fontSize: 56, lineHeight: 60, letterSpacing: -2.24 },
  beside: { marginLeft: 'auto' },
  second: { paddingHorizontal: 20 },
});
