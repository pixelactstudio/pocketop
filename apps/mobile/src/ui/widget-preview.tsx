// The widget as it will be on the home screen, with the values of the last reading. Its sizes are those
// that modules/pocketop-phone draws.
import type { ReactNode } from 'react';
import { StyleSheet, View, type StyleProp, type ViewStyle } from 'react-native';
import Svg, { Path } from 'react-native-svg';
import { when } from '@pocketop/client/format.ts';

import type { WidgetMark } from '@/lib/marks';
import { SHOWS_TITLES, type WidgetKind } from '@/lib/widget-setup';
import type { Shows, WidgetMachine, WidgetService, WidgetValue } from '@/lib/widgets';
import { useSettings } from '@/settings';
import { Fade } from './graphs/frame.tsx';
import { paths, usualStep } from './graphs/path.ts';
import { Icon, type IconName } from './icon.tsx';
import { Logo } from './logo.tsx';
import { Text } from './text.tsx';
import { LAYERS, radius, useTheme, type Color } from './theme.ts';

const DAY = 86_400_000;
const HIGH = 192;

export function WidgetPreview({
  kind,
  shows,
  machine,
  now,
  width,
}: {
  /** One with a machine. */
  kind: Exclude<WidgetKind, 'all' | 'alerts'>;
  shows: Shows;
  /** As Android gets it. */
  machine: WidgetMachine;
  now: number;
  /** Room for it. */
  width: number;
}) {
  const { every } = useSettings();
  const time = machine.time;
  // As in the widgets: two readings in a row did not happen. Never when only the open app reads.
  const old = every > 0 && time !== null && now - time > (2 * every + 15) * 60_000;
  const read = time === null ? '' : when(time, now);
  const shared = { machine, old, read, wide: Math.min(width, 380) };

  if (kind === 'number') return <OneNumber {...shared} shows={shows} />;
  if (kind === 'programs') return <Programs {...shared} by={shows === 'memory' ? 'memory' : 'cpu'} />;
  if (kind === 'services') return <Services {...shared} />;
  if (kind === 'space') return <Space {...shared} />;
  return <Graph {...shared} kind={kind} shows={shows} now={now} width={width} />;
}

type Shared = { machine: WidgetMachine; old: boolean; read: string; wide: number };

/** The ground of a widget. TalkBack reads it as one picture. */
function Frame({
  wide,
  says,
  style,
  children,
}: {
  wide: number;
  says: (string | undefined)[];
  style?: StyleProp<ViewStyle>;
  children: ReactNode;
}) {
  const theme = useTheme();
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={`The widget: ${says.filter(Boolean).join(', ')}`}
      style={[styles.widget, { width: wide, backgroundColor: theme.sheet }, style]}
    >
      {children}
    </View>
  );
}

/** The time of the last reading, and the crossed sign when it is old. */
function Time({ read, crossed }: { read: string; crossed: boolean }) {
  return (
    <>
      {crossed ? (
        <View style={styles.away}>
          <Icon name="offline" size={16} color="textQuiet" />
        </View>
      ) : null}
      <Text color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3}>
        {read}
      </Text>
    </>
  );
}

/** The first line. Below 250 wide, the time stands lower, and the sign is alone here. */
function Head({
  sign,
  title,
  color,
  second,
  read,
  old,
  narrow = false,
}: {
  sign?: { name: IconName; color: Color };
  title: string;
  color: Color;
  second?: string;
  read: string;
  old: boolean;
  narrow?: boolean;
}) {
  return (
    <View style={styles.head}>
      {sign ? <Icon name={sign.name} size={22} color={sign.color} /> : null}
      <Text kind="section" color={color} numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.shrink}>
        {title}
      </Text>
      {second ? (
        <Text kind="headlineName" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.shrink}>
          {second}
        </Text>
      ) : null}
      {read ? (
        <View style={styles.time}>
          {narrow ? null : <Time read={read} crossed={old} />}
          <Icon name="again" size={14} color="textQuiet" />
        </View>
      ) : null}
    </View>
  );
}

/** One machine and the battery, which are squares with the narrow corner, and one graph. */
function Graph({
  kind,
  shows,
  machine,
  old,
  read,
  now,
  width,
}: Shared & { kind: 'machine' | 'graph' | 'battery'; shows: Shows; now: number; width: number }) {
  const wide = Math.min(width, kind === 'graph' ? 380 : 186);
  const narrow = wide < 250;
  const value = machine.values[kind === 'graph' ? shows : kind === 'battery' ? 'battery' : 'cpu'];
  const words = old ? 'textQuiet' : 'text';
  const isPercent = value?.unit === '%';
  const number = value ? (isPercent ? `${value.number}%` : value.number) : '–';
  // Why there is no value, such as `No temperature sensor`.
  const unit = value ? (isPercent ? '' : value.unit) : kind === 'graph' ? (machine.missing[shows] ?? '') : '';
  const beside = narrow ? '' : (value?.beside ?? '');
  const curves = value?.curves ?? [];
  const two = curves.length === 2 && !old;
  const graph = kind === 'graph' ? 96 : 70;
  const charging = kind === 'battery' && !!value?.charging && !old;
  const title = kind === 'graph' && !narrow ? SHOWS_TITLES[shows] : machine.name;
  // Below the number of a narrow one: what it is, or how the battery is doing.
  const below = kind === 'battery' ? (old ? 'Not reachable' : (value?.beside ?? '')) : kind === 'graph' ? SHOWS_TITLES[shows] : 'CPU';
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
    <Frame wide={wide} says={[title, narrow ? below : machine.name, `${number} ${unit}`, value?.beside, read || 'Not read yet']}>
      {value ? <Curves value={value} old={old} battery={kind === 'battery'} now={now} width={wide} height={graph} /> : null}
      <Head
        sign={kind === 'battery' ? { name: charging ? 'charging' : 'battery', color: charging ? 'charging' : words } : undefined}
        title={title}
        color={words}
        second={narrow ? undefined : machine.name}
        read={read}
        old={old}
        narrow={narrow}
      />
      <View style={[styles.numbers, narrow && styles.lower]}>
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
      {narrow ? (
        <View style={styles.under}>
          <Text kind="alertLine" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.shrink}>
            {below}
          </Text>
          <View style={styles.time}>
            {/* `Not reachable` says what the crossed sign says. */}
            <Time read={read} crossed={old && kind !== 'battery'} />
          </View>
        </View>
      ) : null}
    </Frame>
  );
}

/** In the size of 1 by 1: what it is, the number and the machine. */
function OneNumber({ machine, old, shows }: Shared & { shows: Shows }) {
  const value = machine.values[shows];
  // Memory is a part of 100 here and GB everywhere else.
  const text = !value
    ? '–'
    : shows === 'heat'
      ? `${value.number} ${value.unit}`
      : shows === 'memory'
        ? value.percent === null
          ? '–'
          : `${Math.round(value.percent)}%`
        : `${value.number}${value.unit}`;
  const severity = old || shows !== 'disk' ? undefined : machine.alerts.find(({ disk }) => disk === 0)?.severity;
  const color: Color = old ? 'textQuiet' : (severity ?? 'text');
  return (
    <Frame wide={89} says={[SHOWS_TITLES[shows], text, severity, machine.name]} style={styles.tile}>
      <View style={styles.what}>
        {severity ? <Icon name={severity} size={14} color={severity} /> : null}
        <Text kind="smallMedium" color="textQuiet" maxFontSizeMultiplier={1.3}>
          {SHOWS_TITLES[shows]}
        </Text>
      </View>
      <Text kind="figure" color={color} numberOfLines={1} adjustsFontSizeToFit maxFontSizeMultiplier={1.3}>
        {text}
      </Text>
      <Text kind="smallMedium" color={old ? 'textQuiet' : 'text'} numberOfLines={1} maxFontSizeMultiplier={1.3}>
        {machine.name}
      </Text>
    </Frame>
  );
}

/** A mark on its plate of 28. */
function Plate({ mark }: { mark: WidgetMark | null }) {
  const theme = useTheme();
  const size = mark?.filled ? 18 : 16;
  return (
    <View style={[styles.plate, mark && { backgroundColor: theme.raised }]}>
      {mark ? (
        <Svg width={size} height={size} viewBox="0 0 24 24">
          {mark.filled ? (
            <Path d={mark.path} fill={theme.mark} />
          ) : (
            <Path d={mark.path} fill="none" stroke={theme.textQuiet} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" />
          )}
        </Svg>
      ) : null}
    </View>
  );
}

function Programs({ machine, old, read, wide, by }: Shared & { by: 'cpu' | 'memory' }) {
  const title = `${SHOWS_TITLES[by]} by program`;
  const color = old ? 'textQuiet' : 'text';
  const rows = machine.programs?.[by].rows.slice(0, 3) ?? [];
  const instead = rows.length > 0 ? '' : machine.programs ? 'Nothing is busy' : 'Not read yet';
  return (
    <Frame wide={wide} says={[title, machine.name, ...rows.map((row) => `${row.name} ${row.value}`), instead, read]}>
      <Head title={title} color={color} second={machine.name} read={read} old={old} />
      <View style={styles.rows}>
        {rows.map((row, index) => (
          <View key={index} style={styles.row}>
            <Plate mark={row.mark} />
            <Text kind="rowName" color={color} numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.grow}>
              {row.name}
            </Text>
            <Text kind="rowValue" color={color} maxFontSizeMultiplier={1.3}>
              {row.value}
            </Text>
          </View>
        ))}
        {instead ? (
          <Text kind="alertLine" color="textQuiet" style={styles.instead}>
            {instead}
          </Text>
        ) : null}
      </View>
    </Frame>
  );
}

const isDown = ({ state }: WidgetService) => state !== 'running' && state !== 'unknown';

/** What the first line says, as Looks.kt decides it. */
function servicesTitle(services: WidgetService[], first: WidgetService | undefined): string {
  if (first) return `${first.name} ${first.state}`;
  const running = services.filter(({ state }) => state === 'running').length;
  if (running === 0) return 'Not known';
  if (running < services.length) return `${running} of ${services.length} running`;
  return services.length === 1 ? 'Running' : `All ${services.length} running`;
}

function Services({ machine, old, read, wide }: Shared) {
  const theme = useTheme();
  const { services, name } = machine;
  if (services.length === 0) {
    return (
      <Frame wide={wide} says={['Choose services']} style={styles.middle}>
        <Logo size={24} one={theme.accent} />
        <Text kind="textMedium" color="textQuiet" maxFontSizeMultiplier={1.3}>
          Choose services
        </Text>
      </Frame>
    );
  }
  // What failed takes the first line, before all else that is down.
  const down = [...services.filter(({ state }) => state === 'failed'), ...services.filter((one) => isDown(one) && one.state !== 'failed')];
  const first = down[0];
  const colorOf = ({ state }: WidgetService): Color =>
    old || state === 'unknown' ? 'textQuiet' : state === 'failed' ? 'critical' : 'text';
  const signOf = ({ state }: WidgetService): IconName => (state === 'failed' ? 'critical' : 'off');
  const title = servicesTitle(services, first);
  const rest = [...down.slice(1), ...services.filter((one) => !isDown(one))];
  const said = (one: WidgetService) => (isDown(one) ? `${one.name} ${one.state}` : one.name);
  return (
    <Frame wide={wide} says={[title, name, ...rest.map(said), read]}>
      <Head
        sign={first ? { name: signOf(first), color: colorOf(first) } : undefined}
        title={title}
        color={first ? colorOf(first) : old ? 'textQuiet' : 'text'}
        second={name}
        read={read}
        old={old}
      />
      <View style={[styles.rows, styles.grid]}>
        {rest.map((one) => (
          <View key={one.pick} style={[styles.row, styles.cell]}>
            {isDown(one) ? (
              <View style={styles.plate}>
                <Icon name={signOf(one)} size={22} color={colorOf(one)} />
              </View>
            ) : (
              <Plate mark={one.mark} />
            )}
            <Text kind="rowName" color={colorOf(one)} numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.grow}>
              {said(one)}
            </Text>
          </View>
        ))}
      </View>
    </Frame>
  );
}

function Bar({ percent, severity, old }: { percent: number; severity?: 'warning' | 'critical'; old: boolean }) {
  const theme = useTheme();
  const color: Color = old ? 'old' : severity === 'warning' ? 'warningFill' : (severity ?? 'accent');
  return (
    <View style={[styles.bar, { backgroundColor: theme.track }]}>
      <View style={[styles.bar, { backgroundColor: theme[color], width: `${Math.max(2, Math.min(100, percent))}%` }]} />
    </View>
  );
}

function Space({ machine, old, read, wide }: Shared) {
  const [full, ...others] = machine.disks;
  const color = old ? 'textQuiet' : 'text';
  const severityOf = (index: number) => (old ? undefined : machine.alerts.find(({ disk }) => disk === index)?.severity);
  const severity = severityOf(0);
  const instead = full ? '' : (machine.missing.disk ?? 'Not read yet');
  return (
    <Frame
      wide={wide}
      says={['Disk space', machine.name, ...machine.disks.map((disk) => `${disk.name} ${disk.used}, ${disk.free}`), instead, read]}
    >
      <Head title="Disk space" color={color} second={machine.name} read={read} old={old} />
      <View style={styles.columns}>
        <View style={styles.fullest}>
          <Text kind="number" color={severity ?? color} numberOfLines={1} adjustsFontSizeToFit style={styles.number}>
            {full?.used ?? '–'}
          </Text>
          <View style={styles.what}>
            {severity ? <Icon name={severity} size={18} color={severity} /> : null}
            <Text kind="rowName" color={full ? color : 'textQuiet'} numberOfLines={1} style={styles.shrink}>
              {full?.name ?? instead}
            </Text>
          </View>
          {full ? (
            <>
              <Text color="textQuiet" numberOfLines={1}>
                {full.free}
              </Text>
              <View style={styles.foot}>
                <Bar percent={full.percent} severity={severity} old={old} />
              </View>
            </>
          ) : null}
        </View>
        {others.length > 0 ? (
          <View style={styles.others}>
            {others.slice(0, 2).map((disk, index) => (
              <View key={index} style={styles.other}>
                <View style={styles.what}>
                  <Text kind="headlineName" color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3} style={styles.grow}>
                    {disk.name}
                  </Text>
                  <Text kind="figure" color={severityOf(index + 1) ?? color} maxFontSizeMultiplier={1.3}>
                    {disk.used}
                  </Text>
                </View>
                <Bar percent={disk.percent} severity={severityOf(index + 1)} old={old} />
                <Text color="textQuiet" numberOfLines={1} maxFontSizeMultiplier={1.3}>
                  {disk.free}
                </Text>
              </View>
            ))}
          </View>
        ) : null}
      </View>
    </Frame>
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
  tile: { minHeight: 92, alignItems: 'center', justifyContent: 'center', paddingHorizontal: 4 },
  middle: { alignItems: 'center', justifyContent: 'center', gap: 8 },
  curves: { position: 'absolute', left: 0, bottom: 0 },
  head: { flexDirection: 'row', alignItems: 'center', gap: 6, paddingTop: 19, paddingLeft: 20, paddingRight: 19 },
  shrink: { flexShrink: 1 },
  grow: { flex: 1 },
  time: { flexDirection: 'row', alignItems: 'center', gap: 4, marginLeft: 'auto' },
  away: { marginRight: 2 },
  numbers: { flexDirection: 'row', alignItems: 'baseline', gap: 8, marginTop: -1, paddingLeft: 18, paddingRight: 20 },
  lower: { marginTop: 3 },
  number: { fontSize: 56, lineHeight: 60, letterSpacing: -2.24 },
  beside: { marginLeft: 'auto' },
  under: { flexDirection: 'row', alignItems: 'center', gap: 6, marginTop: -2, paddingLeft: 20, paddingRight: 19 },
  what: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  rows: { paddingTop: 5 },
  grid: { flexDirection: 'row', flexWrap: 'wrap', columnGap: 12, paddingHorizontal: 20 },
  row: { flexDirection: 'row', alignItems: 'center', gap: 12, minHeight: 48, paddingHorizontal: 20 },
  cell: { width: '47%', flexGrow: 1, maxWidth: '49%', paddingHorizontal: 0 },
  plate: { width: 28, height: 28, borderRadius: 8, alignItems: 'center', justifyContent: 'center' },
  instead: { paddingHorizontal: 20 },
  columns: { flexGrow: 1, flexDirection: 'row', gap: 28, paddingHorizontal: 20, paddingBottom: 12 },
  fullest: { flex: 136 },
  others: { flex: 176, gap: 8, marginTop: 1 },
  other: { gap: 4 },
  foot: { marginTop: 'auto', paddingBottom: 10 },
  bar: { height: 6, borderRadius: 3 },
});
