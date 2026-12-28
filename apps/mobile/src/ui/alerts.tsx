// Alerts and their rules: the line below the top bar, rules, the form of a rule and what came of it.
import { useEffect, useRef, useState, type ComponentRef } from 'react';
import { Pressable, StyleSheet, TextInput, useWindowDimensions, View, type TextInputProps } from 'react-native';
import Svg, { Rect } from 'react-native-svg';

import type { Fallback } from '../lib/kinds.ts';
import { CheckBox, Switch } from './controls.tsx';
import { Arrow, Icon, Spinner, type IconName } from './icon.tsx';
import { Circle, Mark } from './mark.tsx';
import { MS } from './motion.ts';
import { RowFrame, SIGNS, Words, type Severity } from './rows.tsx';
import { Text } from './text.tsx';
import { radius, space, type, useTheme, type Color } from './theme.ts';

/** Directly below the top bar: the rule that fired, or that the connection was lost. */
export function AlertLine({
  severity,
  text,
  since,
  oneLine = false,
  onPress,
}: {
  severity: Severity | 'connection';
  text: string;
  /** Such as "since 05:20". */
  since?: string;
  /** For what is only said, not an alert: it never takes a second line, its middle gives way. */
  oneLine?: boolean;
  onPress?: () => void;
}) {
  const theme = useTheme();
  const lost = severity === 'connection';
  const sign = lost ? ({ icon: 'offline', color: 'text' } as const) : SIGNS[severity];
  // With large system text the message takes one more line, not a cut end.
  const large = useWindowDimensions().fontScale > 1.15;
  return (
    <RowFrame
      label={[lost ? 'Connection' : severity, text, since].filter(Boolean).join(', ')}
      onPress={onPress}
      style={[styles.alert, lost && { backgroundColor: theme.track }]}
    >
      <Icon name={sign.icon} color={sign.color} />
      <Text
        kind="alertLine"
        color={oneLine ? 'text' : sign.color}
        numberOfLines={oneLine ? 1 : large ? 3 : 2}
        ellipsizeMode={oneLine ? 'middle' : 'tail'}
        style={styles.grow}
        // Its numbers change while nothing new happens, which is nothing to read out each time.
        accessibilityLiveRegion={oneLine ? 'none' : 'polite'}
      >
        {text}
      </Text>
      <View style={styles.right}>
        {since ? (
          <Text kind={lost ? 'textMedium' : 'text'} color={lost ? 'text' : 'textQuiet'}>
            {since}
          </Text>
        ) : null}
        {onPress && !lost ? <Arrow /> : null}
      </View>
    </RowFrame>
  );
}

/** A rule in the list: the sign says what it watches, the second line when it fires. */
export function RuleRow({
  icon,
  name,
  when,
  on,
  firing,
  onChange,
  onPress,
}: {
  icon: IconName;
  name: string;
  when: string;
  on: boolean;
  firing?: Exclude<Severity, 'info'>;
  /** Without it, this phone cannot change the rule, and a word stands in place of the switch. */
  onChange?: (on: boolean) => void;
  onPress: () => void;
}) {
  const theme = useTheme();
  const sign = firing ? SIGNS[firing] : undefined;
  return (
    <View style={styles.rule}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={[name, when, firing && `${firing}, firing now`, on ? 'on' : 'off'].filter(Boolean).join(', ')}
        onPress={onPress}
        style={({ pressed }) => [styles.ruleRow, pressed && { backgroundColor: theme.pressed }]}
      >
        <Circle icon={icon} color={on ? 'text' : 'textQuiet'} />
        <Words title={name} color={on ? 'text' : 'textQuiet'}>
          <View style={styles.fires}>
            {sign ? <Icon name={sign.icon} size={14} color={sign.color} /> : null}
            <Text
              kind="secondLine"
              color={sign ? sign.color : on ? 'textQuiet' : 'textFaint'}
              numberOfLines={2}
              style={styles.shrink}
            >
              {when}
            </Text>
          </View>
        </Words>
        <View style={styles.switchRoom} />
      </Pressable>
      <View style={styles.switch} pointerEvents="box-none">
        {onChange ? (
          <Switch on={on} label={`${name}, rule`} onChange={onChange} />
        ) : (
          <Text color="textQuiet">{on ? 'On' : 'Off'}</Text>
        )}
      </View>
    </View>
  );
}

/** A word of the sentence of a rule that a tap changes. */
export function Word({
  label,
  text,
  icon,
  iconColor = 'text',
  open = false,
  wrong = false,
  onPress,
}: {
  /** What the word says about the rule, such as "limit". */
  label: string;
  text: string;
  icon?: IconName;
  iconColor?: Color;
  /** Its sheet is open, or a finger moves the limit. */
  open?: boolean;
  /** Missing or not possible. */
  wrong?: boolean;
  onPress: () => void;
}) {
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${label}, ${text}${wrong ? ', not possible' : ''}`}
      accessibilityState={{ expanded: open }}
      onPress={onPress}
      hitSlop={{ top: 4, bottom: 4 }}
      style={[
        styles.word,
        { backgroundColor: theme.raised, borderColor: wrong ? theme.critical : open ? theme.chosen : 'transparent' },
      ]}
    >
      {icon ? <Icon name={icon} size={16} color={wrong ? 'critical' : iconColor} /> : null}
      <Text kind="rowName" color={wrong ? 'critical' : 'text'}>
        {text}
      </Text>
    </Pressable>
  );
}

/**
 * The words of a rule as a sentence. A word with a part can be tapped, the others only say what
 * stands around it.
 */
export function Sentence<Part extends string>({
  words,
  open,
  wrong = [],
  severity,
  onPress,
}: {
  words: readonly { text: string; part: Part | null }[];
  /** Whose sheet is open, or whose limit a finger moves. */
  open?: Part | null;
  wrong?: readonly Part[];
  /** Puts its sign before the word of the part `severity`. */
  severity?: Severity;
  onPress: (part: Part) => void;
}) {
  return (
    <View style={styles.sentence}>
      {words.map(({ text, part }, index) =>
        part === null ? (
          <View key={index} style={styles.said}>
            <Text kind="paragraph" color="textQuiet">
              {text}
            </Text>
          </View>
        ) : (
          <Word
            key={index}
            label={part}
            text={text}
            icon={severity && part === 'severity' ? SIGNS[severity].icon : undefined}
            iconColor={severity && part === 'severity' ? SIGNS[severity].color : undefined}
            open={part === open}
            wrong={wrong.includes(part)}
            onPress={() => onPress(part)}
          />
        ),
      )}
    </View>
  );
}

/** A field of a form. Its label stands above it and stays there. */
export function Field({
  label,
  code = false,
  wrong,
  value,
  onFocus,
  onBlur,
  focused = false,
  autoFocus = false,
  ...props
}: TextInputProps & {
  label: string;
  /** The text of a condition. */
  code?: boolean;
  /** What is wrong, in words. */
  wrong?: string;
  /** Only for pictures of the field while somebody types. */
  focused?: boolean;
}) {
  const theme = useTheme();
  const [typing, setTyping] = useState(false);
  const input = useRef<ComponentRef<typeof TextInput>>(null);
  // A field in a sheet is there before the window of the sheet, and then `autoFocus` brings no keyboard.
  useEffect(() => {
    if (!autoFocus) return;
    // When the sheet has arrived.
    const timer = setTimeout(() => input.current?.focus(), MS.sheetIn + 50);
    return () => clearTimeout(timer);
  }, [autoFocus]);
  return (
    <View style={styles.field}>
      <Text kind="secondLine" color="textQuiet">
        {label}
      </Text>
      <View
        style={[
          styles.box,
          {
            backgroundColor: theme.raised,
            borderColor: wrong ? theme.critical : typing || focused ? theme.chosen : 'transparent',
          },
        ]}
      >
        <TextInput
          ref={input}
          accessibilityLabel={wrong ? `${label}. ${wrong}` : label}
          autoCorrect={false}
          autoCapitalize={code ? 'none' : undefined}
          value={value}
          onFocus={(event) => {
            setTyping(true);
            onFocus?.(event);
          }}
          onBlur={(event) => {
            setTyping(false);
            onBlur?.(event);
          }}
          placeholderTextColor={theme.textQuiet}
          cursorColor={theme.accent}
          selectionColor={theme.accent}
          {...props}
          style={[code ? type.logLine : type.paragraph, styles.input, { color: theme.text }]}
        />
      </View>
      {wrong ? (
        <View style={styles.note} accessibilityLiveRegion="polite">
          <Icon name="critical" size={16} color="critical" />
          <Text kind="secondLine" color="critical" style={styles.grow}>
            {wrong}
          </Text>
        </View>
      ) : null}
    </View>
  );
}

/** One of several, in a sheet. A tap chooses it and closes the sheet. */
export function OptionRow({
  title,
  second,
  value,
  severity,
  chosen,
  onPress,
}: {
  title: string;
  second?: string;
  /** What it is now. */
  value?: string;
  /** For how bad an alert is. */
  severity?: Severity;
  chosen: boolean;
  onPress: () => void;
}) {
  return (
    <RowFrame
      label={[title, second, value].filter(Boolean).join(', ')}
      role="radio"
      state={{ checked: chosen }}
      onPress={onPress}
      style={styles.option}
    >
      {severity ? <Icon name={SIGNS[severity].icon} color={SIGNS[severity].color} /> : null}
      <Words title={title} second={second} />
      {value ? <Text color="textQuiet">{value}</Text> : null}
      <View style={styles.checkRoom}>{chosen ? <Icon name="done" /> : null}</View>
    </RowFrame>
  );
}

/** Several can be chosen: who gets a message, or what a widget shows. */
export function CheckRow({
  name,
  inside,
  kind,
  title,
  second,
  checked,
  off = false,
  onChange,
}: {
  /** Of the service, for its mark. */
  name: string;
  /** For the mark, see there. */
  inside?: string;
  kind?: Fallback;
  title: string;
  second?: string;
  checked: boolean;
  /** Cannot be chosen now, such as when there are enough. */
  off?: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <RowFrame
      label={[title, second].filter(Boolean).join(', ')}
      role="checkbox"
      state={{ checked, disabled: off }}
      onPress={() => onChange(!checked)}
      style={off && styles.off}
    >
      <Mark name={name} inside={inside} kind={kind} />
      <Words title={title} second={second} />
      <CheckBox checked={checked} />
    </RowFrame>
  );
}

/** A receiver, or a kind of receiver, with the mark of the service. */
export function ReceiverRow({
  name,
  title,
  second,
  value,
  broken,
  onPress,
}: {
  name: string;
  title: string;
  second?: string;
  value?: string;
  /** The answer of the other side when the agent could not send. */
  broken?: string;
  /** Without it, the row only says which receiver this is. */
  onPress?: () => void;
}) {
  return (
    <RowFrame
      label={[title, broken ? `could not send: ${broken}` : second, value].filter(Boolean).join(', ')}
      onPress={onPress}
      style={styles.receiver}
    >
      <Mark name={name} />
      <Words title={title} second={broken ? undefined : second}>
        {broken ? (
          <View style={styles.problem}>
            <View style={styles.signPlace}>
              <Icon name="critical" size={14} color="critical" />
            </View>
            <Text kind="secondLine" color="critical" style={styles.grow}>
              {broken}
            </Text>
          </View>
        ) : null}
      </Words>
      <View style={styles.right}>
        {value ? <Text color="textQuiet">{value}</Text> : null}
        {onPress ? <Arrow /> : null}
      </View>
    </RowFrame>
  );
}

/** What came out of something one did. Stands right below it until the next try. */
export function Result({ kind, text }: { kind: 'good' | 'wrong' | 'working' | 'note'; text: string }) {
  const theme = useTheme();
  return (
    <View style={styles.result} accessible accessibilityLiveRegion={kind === 'wrong' ? 'assertive' : 'polite'}>
      <View style={[styles.plate, { backgroundColor: theme.raised }]}>
        <View style={styles.resultSign}>
          {kind === 'working' ? (
            <Spinner color="textQuiet" />
          ) : (
            <Icon
              name={kind === 'good' ? 'done' : kind === 'wrong' ? 'critical' : 'info'}
              color={kind === 'good' ? 'text' : kind === 'wrong' ? 'critical' : 'textQuiet'}
            />
          )}
        </View>
        <Text kind="paragraph" color={kind === 'working' ? 'textQuiet' : 'text'} style={styles.grow}>
          {text}
        </Text>
      </View>
    </View>
  );
}

/** Holds the fields that are seldom needed. Its second line says what they are set to. */
export function FoldRow({
  title,
  second,
  open,
  onPress,
}: {
  title: string;
  second: string;
  open: boolean;
  onPress: () => void;
}) {
  return (
    <RowFrame label={`${title}, ${second}`} state={{ expanded: open }} onPress={onPress}>
      <Words title={title} second={second} />
      <Icon name={open ? 'fold' : 'unfold'} color="textQuiet" />
    </RowFrame>
  );
}

/** An alert of the last days, and below it when. Several share one time, so the axis stands once. */
export function FiredRow({
  severity,
  title,
  second,
  duration,
  range,
  fired,
  onPress,
}: {
  severity: Severity;
  title: string;
  second: string;
  duration: string;
  /** The time that all rows of the list share. */
  range: { from: number; to: number };
  fired: readonly { from: number; to: number }[];
  onPress?: () => void;
}) {
  const theme = useTheme();
  const [width, setWidth] = useState(0);
  const x = (time: number) => Math.min(width, Math.max(0, ((time - range.from) / (range.to - range.from)) * width));
  return (
    <View style={styles.fired}>
      <RowFrame label={[severity, title, second, duration].join(', ')} onPress={onPress} style={styles.firedLine}>
        <Circle icon={SIGNS[severity].icon} color={SIGNS[severity].color} />
        <Words title={title}>
          {/* Two lines, so a long rule name does not cut off the time. */}
          <Text kind="secondLine" color="textQuiet" numberOfLines={2}>
            {second}
          </Text>
        </Words>
        <View style={styles.right}>
          <Text kind="rowValue">{duration}</Text>
          {onPress ? <Arrow /> : null}
        </View>
      </RowFrame>
      <View onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)} style={{ height: 8 }}>
        <Svg width={width} height={8}>
          <Rect width={width} height={8} fill={theme.track} />
          {fired.map(({ from, to }) => {
            // Short alerts stay wide enough to be seen, with a gap on each side.
            const wide = Math.max(7, x(to) - x(from));
            const left = Math.min(x(from), width - wide);
            return [
              <Rect key={`${from}-gap`} x={left - 1} width={wide + 2} height={8} fill={theme.sheet} />,
              <Rect
                key={from}
                x={left}
                width={wide}
                height={8}
                fill={theme[severity === 'critical' ? 'critical' : severity === 'warning' ? 'warningFill' : 'accent']}
              />,
            ];
          })}
        </Svg>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  grow: { flex: 1 },
  shrink: { flexShrink: 1 },
  right: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  alert: { minHeight: 48, gap: 10 },
  rule: { flexDirection: 'row' },
  ruleRow: { flex: 1, minHeight: 64, flexDirection: 'row', alignItems: 'center', gap: space.mark, paddingHorizontal: space.margin, paddingVertical: 4 },
  fires: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  switchRoom: { width: 44 },
  switch: { position: 'absolute', right: space.margin, top: 0, bottom: 0, width: 44, alignItems: 'flex-end', justifyContent: 'center' },
  word: { minHeight: 40, borderRadius: radius.mark, borderWidth: 1.5, paddingHorizontal: 11.5, flexDirection: 'row', alignItems: 'center', gap: 6 },
  sentence: { flexDirection: 'row', flexWrap: 'wrap', gap: 8, paddingVertical: 4, paddingHorizontal: space.margin },
  said: { minHeight: 40, justifyContent: 'center' },
  field: { paddingHorizontal: space.margin, paddingVertical: 8, gap: 6 },
  box: { minHeight: 52, borderRadius: radius.card, borderWidth: 1.5, paddingHorizontal: 14.5, justifyContent: 'center' },
  input: { padding: 0 },
  note: { flexDirection: 'row', gap: 6 },
  option: { minHeight: 56 },
  off: { opacity: 0.5 },
  checkRoom: { width: 20, height: 20 },
  receiver: { paddingVertical: 10 },
  problem: { flexDirection: 'row', gap: 5 },
  signPlace: { height: 18, justifyContent: 'center' },
  result: { paddingTop: 4, paddingHorizontal: space.margin, paddingBottom: 12 },
  plate: { flexDirection: 'row', gap: 10, borderRadius: radius.card, paddingVertical: 14, paddingLeft: 14, paddingRight: 16 },
  resultSign: { width: 20, height: 22, justifyContent: 'center' },
  fired: { paddingBottom: 12 },
  firedLine: { minHeight: 60 },
});
