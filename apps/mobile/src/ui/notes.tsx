// What the app says by itself: that something worked, that the phone may not do something, and
// that the machine is too old.
import { useEffect, useEffectEvent } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';
import Animated, { FadeIn, FadeInDown, FadeOut } from 'react-native-reanimated';

import { Button } from './button.tsx';
import { Icon } from './icon.tsx';
import { LogText } from './logs.tsx';
import { MS, useReducedMotion } from './motion.ts';
import { FactRow, SectionTitle } from './rows.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

/**
 * Says for four seconds that something worked, above the lower edge. With an action it stays for
 * eight seconds. Mounted while there is something to say.
 */
export function Toast({
  text,
  action,
  bottom = space.margin,
  left = 0,
  onDone,
}: {
  text: string;
  /** Such as "Undo". */
  action?: { label: string; onPress: () => void };
  /** From the lower edge, above the tabs where there are tabs. */
  bottom?: number;
  /** Where the page begins that says it, of two beside each other. */
  left?: number;
  onDone: () => void;
}) {
  const theme = useTheme();
  const still = useReducedMotion();
  const done = useEffectEvent(onDone);
  const time = action ? 8000 : 4000;
  useEffect(() => {
    const timer = setTimeout(done, time);
    return () => clearTimeout(timer);
  }, [text, time]);
  return (
    <Animated.View
      entering={still ? FadeIn.duration(MS.fade) : FadeInDown.duration(MS.change)}
      exiting={FadeOut.duration(MS.change)}
      pointerEvents="box-none"
      style={[styles.place, { bottom, left: left + space.margin }]}
    >
      <View style={[styles.toast, { backgroundColor: theme.chosen }]} accessibilityLiveRegion="polite">
        <Icon name="done" color="onChosen" />
        <Text kind="textMedium" color="onChosen" style={styles.shrink}>
          {text}
        </Text>
        {action ? (
          <Pressable accessibilityRole="button" onPress={action.onPress} hitSlop={14} style={styles.action}>
            <Text kind="textStrong" color="onChosen">
              {action.label}
            </Text>
          </Pressable>
        ) : null}
      </View>
    </Animated.View>
  );
}

/** What only the settings of Android can change, and the button that opens them. */
export function InSettings({ title, texts, onPress }: { title: string; texts: string[]; onPress: () => void }) {
  return (
    <View>
      <SectionTitle title={title} />
      {texts.map((text) => (
        <Text key={text} kind="paragraph" color="textQuiet" style={styles.says}>
          {text}
        </Text>
      ))}
      <View style={styles.open}>
        <Button kind="quiet" label="Open the settings of the phone" onPress={onPress} />
      </View>
    </View>
  );
}

/** Something that only works after a command on the machine. Stands where the action would stand. */
export function NotAllowed({
  title,
  text,
  command,
  onCopy,
}: {
  title: string;
  text: string;
  command: string;
  onCopy: () => void;
}) {
  return (
    <View style={styles.not}>
      <Text kind="section" accessibilityRole="header">
        {title}
      </Text>
      <Text kind="paragraph" color="textQuiet" style={styles.why}>
        {text}
      </Text>
      <LogText>{command}</LogText>
      <View style={styles.copy}>
        <Button kind="quiet" label="Copy the command" onPress={onCopy} />
      </View>
    </View>
  );
}

/**
 * A page that the version of Pocketop on this machine does not know yet. It takes the place of
 * everything below the top bar, on the sheet.
 */
export function TooOld({
  machine,
  says,
  needs,
  has,
  command,
  onCopy,
}: {
  machine: string;
  /** What the version there cannot do. */
  says: string;
  /** The version the page needs, and the one of the machine. */
  needs: string;
  has: string;
  /** For the system of the machine. */
  command: string;
  onCopy: () => void;
}) {
  return (
    <View>
      <View style={styles.what}>
        <Text kind="title" accessibilityRole="header">{`Update Pocketop on ${machine}`}</Text>
        <Text kind="paragraph" color="textQuiet">
          {says}
        </Text>
      </View>
      <FactRow name="This page needs" value={needs} />
      <FactRow name={`${machine} has`} value={has} />
      <View style={styles.apart}>
        <NotAllowed
          title="How to update it"
          text={`Run the command that installed it once more on ${machine}. Config, history and paired devices stay.`}
          command={command}
          onCopy={onCopy}
        />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  says: { paddingHorizontal: space.margin, paddingTop: 4, paddingBottom: 12 },
  open: { paddingHorizontal: space.margin, paddingTop: 8, paddingBottom: 4 },
  what: { paddingTop: 16, paddingHorizontal: space.margin, paddingBottom: 8, gap: 8 },
  apart: { marginTop: space.margin },
  shrink: { flexShrink: 1 },
  place: { position: 'absolute', left: space.margin, right: space.margin, alignItems: 'center' },
  toast: { minHeight: 48, borderRadius: 24, flexDirection: 'row', alignItems: 'center', gap: 8, paddingLeft: 16, paddingRight: 20 },
  action: { paddingLeft: 8 },
  not: { paddingTop: 16, paddingHorizontal: space.margin, paddingBottom: 8 },
  why: { marginTop: 4, marginBottom: 12 },
  copy: { marginTop: 8 },
});
