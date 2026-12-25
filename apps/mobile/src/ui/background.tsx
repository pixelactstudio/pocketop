// How often this phone reads the machines by itself, and what of the phone holds it back.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import phone from '../../modules/pocketop-phone/index.ts';
import { ago } from '../lib/format.ts';
import { EVERY, everyTitle } from '../lib/settings.ts';
import { changeSettings, useSettings } from '../settings.ts';
import { OptionRow } from './alerts.tsx';
import { Button } from './button.tsx';
import { useNow } from './now.ts';
import { ListRow } from './rows.tsx';
import { SheetOverPage } from './sheet.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';
import { useBack } from './use-back.ts';

/** One reading does both, so there is one choice for the notifications and the widgets. */
export function EveryRow() {
  const { every } = useSettings();
  const [open, setOpen] = useState(false);
  return (
    <>
      <ListRow
        icon="history"
        title="Read in the background"
        second={every === 0 ? 'Only when I open the app' : 'For notifications and widgets'}
        value={every === 0 ? 'Off' : everyTitle(every)}
        onPress={() => setOpen(true)}
      />
      <SheetOverPage
        visible={open}
        title="Read in the background"
        sub="For notifications and widgets together"
        onClose={() => setOpen(false)}
      >
        {EVERY.map((value) => (
          <OptionRow
            key={value}
            title={everyTitle(value)}
            second={value === 0 ? 'No notifications while it is closed' : undefined}
            chosen={value === every}
            onPress={() => {
              changeSettings({ every: value });
              setOpen(false);
            }}
          />
        ))}
      </SheetOverPage>
    </>
  );
}

const HELD = {
  restricted: ['This phone does not let Pocketop work in the background.', 'Open its battery settings'],
  saver: ['The battery saver is on, so readings come late or not at all.', 'Open the battery saver'],
  asleep: ['This phone put Pocketop to sleep while you did not use it, so readings came late.', 'Open its battery settings'],
} as const;

/** When it was read the last time, and what holds the next reading back. Nothing while it is off. */
export function HeldBack() {
  const { every, tell } = useSettings();
  const [{ held, last }, setState] = useState(() => phone.background());
  useBack(() => setState(phone.background()));
  const now = useNow();
  if (every === 0 || !(tell.on || phone.hasWidgets())) return null;
  return (
    <View style={styles.held}>
      {held ? (
        <>
          <Text kind="paragraph" color="warning">
            {HELD[held][0]}
          </Text>
          <Button label={HELD[held][1]} kind="quiet" onPress={() => phone.openBackgroundSettings()} />
        </>
      ) : null}
      {last === null ? null : (
        <Text kind="secondLine" color="textQuiet">
          {`Last read in the background: ${ago(last, now)}`}
        </Text>
      )}
    </View>
  );
}

const styles = StyleSheet.create({ held: { paddingHorizontal: space.margin, gap: 12 } });
