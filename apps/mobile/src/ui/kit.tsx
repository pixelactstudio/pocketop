// The few building blocks that all screens share.
import { SymbolView, type SymbolViewProps } from 'expo-symbols';
import type { PropsWithChildren, ReactNode } from 'react';
import {
  ActivityIndicator,
  Pressable,
  StyleSheet,
  Text as NativeText,
  TextInput,
  View,
  type TextInputProps,
  type TextProps,
} from 'react-native';

import { useColors, type Colors } from './theme.ts';

type SymbolName = Extract<SymbolViewProps['name'], object>['android'];

export function Icon({ name, color, size = 24 }: { name: SymbolName; color?: string; size?: number }) {
  const colors = useColors();
  return (
    <View accessible={false} importantForAccessibility="no-hide-descendants">
      <SymbolView name={{ android: name }} tintColor={color ?? colors.muted} size={size} />
    </View>
  );
}

const sizes = StyleSheet.create({
  headline: { fontSize: 28, lineHeight: 34, fontWeight: '500' },
  title: { fontSize: 18, lineHeight: 24, fontWeight: '500' },
  body: { fontSize: 15, lineHeight: 21 },
  small: { fontSize: 13, lineHeight: 18 },
});

/** All digits have the same width, so that numbers do not wobble when they change. */
export function Text({
  size = 'body',
  color = 'ink',
  strong,
  style,
  ...props
}: TextProps & { size?: keyof typeof sizes; color?: keyof Colors; strong?: boolean }) {
  const colors = useColors();
  return (
    <NativeText
      {...props}
      style={[sizes[size], styles.digits, { color: colors[color] }, strong && styles.strong, style]}
    />
  );
}

export function Card({ title, right, children }: PropsWithChildren<{ title?: string; right?: ReactNode }>) {
  const colors = useColors();
  return (
    <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.line }]}>
      {title ? (
        <View style={styles.between}>
          <Text strong accessibilityRole="header">
            {title}
          </Text>
          {right}
        </View>
      ) : null}
      {children}
    </View>
  );
}

/** A name on the left and a value on the right, read out together. */
export function Fact({ name, value }: { name: string; value: string }) {
  return (
    <View accessible style={[styles.between, styles.fact]}>
      <Text color="muted">{name}</Text>
      <Text selectable style={styles.value}>
        {value}
      </Text>
    </View>
  );
}

export function Button({
  label,
  icon,
  kind = 'plain',
  busy = false,
  onPress,
}: {
  label: string;
  icon?: SymbolName;
  kind?: 'filled' | 'plain' | 'danger';
  busy?: boolean;
  onPress: () => void;
}) {
  const colors = useColors();
  const color = kind === 'filled' ? 'onAccent' : kind === 'danger' ? 'danger' : 'accent';
  return (
    <View style={styles.clip}>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ busy, disabled: busy }}
        disabled={busy}
        onPress={onPress}
        android_ripple={{ color: colors.ripple }}
        style={[
          styles.button,
          kind === 'filled'
            ? { backgroundColor: colors.accent }
            : { borderWidth: 1, borderColor: colors.line, backgroundColor: colors.surface },
        ]}
      >
        {busy ? (
          <ActivityIndicator color={colors[color]} />
        ) : icon ? (
          <Icon name={icon} color={colors[color]} size={20} />
        ) : null}
        <Text strong color={color}>
          {label}
        </Text>
      </Pressable>
    </View>
  );
}

export function IconButton({
  name,
  label,
  disabled = false,
  onPress,
}: {
  name: SymbolName;
  label: string;
  disabled?: boolean;
  onPress: () => void;
}) {
  const colors = useColors();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      android_ripple={{ color: colors.ripple, borderless: true, radius: 24 }}
      style={[styles.iconButton, disabled && styles.disabled]}
    >
      <Icon name={name} color={colors.ink} />
    </Pressable>
  );
}

/** One choice out of a few. */
export function Choice<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  /** What is chosen, for screen readers. */
  label: string;
  options: readonly T[];
  value: T | null;
  onChange: (value: T) => void;
}) {
  const colors = useColors();
  return (
    <View accessibilityRole="radiogroup" accessibilityLabel={label} style={styles.choice}>
      {options.map((option) => {
        const selected = option === value;
        return (
          <View key={option} style={[styles.clip, styles.segment]}>
            <Pressable
              accessibilityRole="radio"
              accessibilityState={{ checked: selected }}
              onPress={() => onChange(option)}
              android_ripple={{ color: colors.ripple }}
              hitSlop={{ top: 4, bottom: 4 }}
              style={[
                styles.option,
                { borderColor: selected ? colors.tint : colors.line },
                selected && { backgroundColor: colors.tint },
              ]}
            >
              <Text strong color={selected ? 'accent' : 'muted'}>
                {option}
              </Text>
            </Pressable>
          </View>
        );
      })}
    </View>
  );
}

/** On or off, on its own. */
export function Check({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  const colors = useColors();
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityState={{ checked }}
      accessibilityLabel={label}
      android_ripple={{ color: colors.ripple }}
      onPress={() => onChange(!checked)}
      style={[styles.row, styles.check]}
    >
      <Icon name={checked ? 'check_box' : 'check_box_outline_blank'} color={checked ? colors.accent : undefined} />
      <Text style={styles.grow}>{label}</Text>
    </Pressable>
  );
}

/** Leads to another screen. */
export function Row({
  icon,
  title,
  text,
  onPress,
}: {
  icon: SymbolName;
  title: string;
  text?: string;
  onPress: () => void;
}) {
  const colors = useColors();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={text ? `${title}. ${text}` : title}
      android_ripple={{ color: colors.ripple }}
      onPress={onPress}
      style={styles.link}
    >
      <Icon name={icon} size={20} />
      <View style={styles.grow}>
        <Text strong>{title}</Text>
        {text ? (
          <Text size="small" color="muted">
            {text}
          </Text>
        ) : null}
      </View>
      <Icon name="chevron_right" size={20} />
    </Pressable>
  );
}

export function Field({ label, ...props }: TextInputProps & { label: string }) {
  const colors = useColors();
  return (
    <View style={styles.field}>
      <Text size="small" color="muted">
        {label}
      </Text>
      <TextInput
        accessibilityLabel={label}
        autoCorrect={false}
        placeholderTextColor={colors.muted}
        selectionColor={colors.first}
        {...props}
        style={[
          styles.input,
          { color: colors.ink, borderColor: colors.line, backgroundColor: colors.surface },
        ]}
      />
    </View>
  );
}

export function Search({ label, value, onChange }: { label: string; value: string; onChange: (text: string) => void }) {
  const colors = useColors();
  return (
    <View style={[styles.search, { borderColor: colors.line, backgroundColor: colors.surface }]}>
      <Icon name="search" size={20} />
      <TextInput
        accessibilityLabel={label}
        autoCapitalize="none"
        autoCorrect={false}
        onChangeText={onChange}
        placeholder={label}
        placeholderTextColor={colors.muted}
        returnKeyType="search"
        selectionColor={colors.first}
        style={[styles.searchInput, { color: colors.ink }]}
        value={value}
      />
      {value ? <IconButton name="close" label="Clear search" onPress={() => onChange('')} /> : null}
    </View>
  );
}

/** What went wrong with something the user just did. */
export function Problem({ text }: { text: string }) {
  const colors = useColors();
  return (
    <View style={styles.row} accessibilityLiveRegion="assertive">
      <Icon name="error" color={colors.critical} />
      <Text style={styles.grow}>{text}</Text>
    </View>
  );
}

/** Fills the place of content that is not there: loading, empty, or failed. */
export function Notice({
  icon,
  title,
  text,
  busy,
  children,
}: PropsWithChildren<{ icon?: SymbolName; title: string; text?: string; busy?: boolean }>) {
  const colors = useColors();
  return (
    <View style={styles.notice} accessibilityLiveRegion="polite">
      {busy ? <ActivityIndicator color={colors.first} /> : icon ? <Icon name={icon} size={32} /> : null}
      <Text size="title" style={styles.center}>
        {title}
      </Text>
      {text ? (
        <Text color="muted" style={styles.center}>
          {text}
        </Text>
      ) : null}
      {children}
    </View>
  );
}

export function Bar({ percent, color = 'first' }: { percent: number; color?: keyof Colors }) {
  const colors = useColors();
  return (
    <View style={[styles.bar, { backgroundColor: colors.line }]}>
      <View
        style={[
          styles.bar,
          { backgroundColor: colors[color], width: `${Math.min(100, Math.max(0, percent))}%` },
        ]}
      />
    </View>
  );
}

/** Colored by how full it is. The number next to it says the same. */
export function Meter({ percent }: { percent: number }) {
  return <Bar percent={percent} color={percent >= 95 ? 'critical' : percent >= 85 ? 'warning' : 'first'} />;
}

export const styles = StyleSheet.create({
  digits: { fontVariant: ['tabular-nums'] },
  strong: { fontWeight: '500' },
  center: { textAlign: 'center' },
  content: { padding: 12, gap: 12 },
  card: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 16, gap: 12 },
  between: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', gap: 12 },
  row: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  grow: { flex: 1 },
  fact: { alignItems: 'flex-start' },
  value: { flexShrink: 1, textAlign: 'right' },
  /** Keeps the ripple inside the round corners. */
  clip: { borderRadius: 24, overflow: 'hidden' },
  button: {
    minHeight: 48,
    borderRadius: 24,
    paddingHorizontal: 24,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 8,
  },
  iconButton: { width: 48, height: 48, alignItems: 'center', justifyContent: 'center' },
  disabled: { opacity: 0.4 },
  /** Only wraps with a large font. */
  choice: { flexDirection: 'row', flexWrap: 'wrap', gap: 6 },
  segment: { flexGrow: 1 },
  option: {
    minHeight: 40,
    borderRadius: 24,
    borderWidth: 1,
    paddingHorizontal: 8,
    alignItems: 'center',
    justifyContent: 'center',
  },
  check: { minHeight: 48 },
  link: {
    minHeight: 60,
    flexDirection: 'row',
    alignItems: 'center',
    paddingHorizontal: 16,
    paddingVertical: 8,
    gap: 12,
  },
  field: { gap: 4 },
  input: { minHeight: 52, borderWidth: 1, borderRadius: 12, paddingHorizontal: 14, fontSize: 16 },
  search: {
    flexDirection: 'row',
    alignItems: 'center',
    borderWidth: 1,
    borderRadius: 26,
    paddingLeft: 16,
    height: 52,
    gap: 8,
  },
  searchInput: { flex: 1, height: 50, fontSize: 16 },
  notice: { alignItems: 'center', justifyContent: 'center', padding: 32, gap: 12 },
  bar: { height: 6, borderRadius: 3, overflow: 'hidden' },
});
