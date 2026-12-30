// Lines of a log and what belongs to them.
import { useState } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import Svg, { G, Rect } from 'react-native-svg';
import { clock } from '@pocketop/client/format.ts';

import { Icon } from './icon.tsx';
import { RowFrame, SIGNS } from './rows.tsx';
import { Text } from './text.tsx';
import { radius, space, useTheme } from './theme.ts';

/** Of the map of lines a minute. */
const MAP = 48;
const HALF_HOUR = 30 * 60_000;
/** Room for the words of one time below the map. */
const TIME = 64;

/** Two lines of text at most, the rest is in the sheet that opens. Info has no sign. */
export function LogLine({
  time,
  source,
  text,
  severity = 'info',
  find,
  onPress,
}: {
  time: string;
  /** Such as "smartd.service". */
  source: string;
  text: string;
  severity?: 'info' | 'warning' | 'error';
  /** What is searched for stands out in the text. */
  find?: string | null;
  onPress?: () => void;
}) {
  const theme = useTheme();
  const sign = severity === 'info' ? undefined : SIGNS[severity === 'error' ? 'critical' : 'warning'];
  return (
    <RowFrame
      label={[severity !== 'info' && severity, time, source, text].filter(Boolean).join(', ')}
      onPress={onPress}
      style={styles.line}
    >
      <View style={styles.sign}>
        {sign ? (
          <Icon name={sign.icon} size={16} color={sign.color} />
        ) : (
          <View style={[styles.dot, { backgroundColor: theme.chevron }]} />
        )}
      </View>
      <View style={styles.words}>
        <View style={styles.head}>
          <Text kind="logTime" color="textQuiet">
            {time}
          </Text>
          <Text kind="secondLineMedium" color={sign?.color ?? 'textQuiet'} numberOfLines={1} style={styles.grow}>
            {source}
          </Text>
        </View>
        <Text kind="logLine" color={find ? 'textQuiet' : 'text'} numberOfLines={2}>
          {find ? marked(text, find) : text}
        </Text>
      </View>
    </RowFrame>
  );
}

/** The text in parts, the places of `find` in the plain colour of text. Upper and lower case are the same. */
function marked(text: string, find: string) {
  const escaped = find.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return text.split(new RegExp(`(${escaped})`, 'i')).map((part, index) =>
    index % 2 ? (
      <Text key={index} kind="logLine">
        {part}
      </Text>
    ) : (
      part
    ),
  );
}

/** Text of a machine, complete and with its line ends: a line of the log, a command. */
export function LogText({ children }: { children: string }) {
  const theme = useTheme();
  return (
    <View style={[styles.plate, { backgroundColor: theme.raised }]}>
      <Text kind="logLine" selectable>
        {children}
      </Text>
    </View>
  );
}

/** Over a log that is paused. Goes to the newest line and starts again. */
export function NewLines({ count, onPress }: { count: number; onPress: () => void }) {
  const theme = useTheme();
  const label = `${count} new ${count === 1 ? 'line' : 'lines'}`;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      hitSlop={2}
      style={({ pressed }) => [styles.new, { backgroundColor: theme.chosen, opacity: pressed ? 0.85 : 1 }]}
    >
      <Icon name="newest" size={18} color="onChosen" />
      <Text kind="textMedium" color="onChosen">
        {label}
      </Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  line: { alignItems: 'flex-start', gap: 10, paddingVertical: 7, minHeight: 48 },
  sign: { width: 16, height: 16, alignItems: 'center', justifyContent: 'center' },
  dot: { width: 4, height: 4, borderRadius: 2 },
  words: { flex: 1, gap: 1 },
  head: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  grow: { flex: 1 },
  times: { height: 20 },
  time: { position: 'absolute', width: TIME, textAlign: 'center' },
  plate: { borderRadius: radius.card, paddingVertical: 14, paddingHorizontal: space.margin },
  new: {
    alignSelf: 'center',
    minHeight: 44,
    borderRadius: 22,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    paddingLeft: 14,
    paddingRight: 18,
  },
});

/** The lines of each minute as a bar, warnings and errors on top of it, the time below. */
export function LogMap({
  minutes,
  at = null,
  lit,
  label,
}: {
  minutes: readonly { time: number; lines: number; warnings: number; errors: number }[];
  /** The minute that the list below has reached, while it stands still. */
  at?: number | null;
  /** The minutes that hold what is searched for. The others are dimmed. */
  lit?: ReadonlySet<number>;
  /** What the bars say, in words. */
  label: string;
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const most = Math.max(1, ...minutes.map(({ lines }) => lines));
  const slot = width / Math.max(1, minutes.length);
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={label}
      onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}
    >
      <Svg width={width} height={MAP}>
        {minutes.map(({ time, lines, warnings, errors }, index) => {
          if (!width) return null;
          // A minute with one line is still seen.
          const tall = (count: number) => (count ? Math.max(2, (count / most) * MAP) : 0);
          const [all, bad, worst] = [tall(lines), tall(warnings + errors), tall(errors)];
          const bar = (height: number, color: string) => (
            <Rect x={index * slot} y={MAP - all} width={Math.max(1, slot - 1)} height={height} fill={color} />
          );
          return (
            <G key={time}>
              <G opacity={lit && !lit.has(time) ? 0.35 : 1}>
                {bar(all, theme.accent)}
                {bad ? bar(bad, theme.warningFill) : null}
                {worst ? bar(worst, theme.critical) : null}
              </G>
              {time === at ? <Rect x={index * slot} y={0} width={2} height={MAP} fill={theme.text} /> : null}
            </G>
          );
        })}
      </Svg>
      <View style={styles.times}>
        {minutes.map(({ time }, index) => {
          const x = index * slot;
          // Every half hour, but not where the words would be cut.
          if (time % HALF_HOUR !== 0 || x < TIME / 2 || x > width - TIME / 2) return null;
          return (
            <Text key={time} kind="logTime" color="textFaint" style={[styles.time, { left: x - TIME / 2 }]}>
              {clock(time)}
            </Text>
          );
        })}
      </View>
    </View>
  );
}
