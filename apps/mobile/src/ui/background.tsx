// How often this phone reads the values for the widgets by itself, and what holds it back.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import phone, { type Background } from '../../modules/pocketop-phone/index.ts';
import { EVERY, everyTitle, widgetsRead } from '../lib/settings.ts';
import { when } from '../lib/format.ts';
import { changeSettings, useSettings } from '../settings.ts';
import { OptionRow } from './alerts.tsx';
import { Button } from './button.tsx';
import { useNow } from './now.ts';
import { ListRow } from './rows.tsx';
import { SheetOverPage } from './sheet.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';
import { useBack } from './use-back.ts';

/** Looks again whenever somebody comes back, such as from the settings of Android. */
export function useBackground(): Background {
  const [background, setBackground] = useState(() => phone.background());
  useBack(() => setBackground(phone.background()));
  return background;
}

/** One choice for all widgets. The question for alerts has its own time. */
export function EveryRow() {
  const { every } = useSettings();
  const { held, last } = useBackground();
  const now = useNow();
  const [open, setOpen] = useState(false);
  return (
    <>
      <ListRow icon="history" title="Widgets" second={widgetsRead(every, held, last, now)} onPress={() => setOpen(true)} />
      <SheetOverPage visible={open} title="Widgets" onClose={() => setOpen(false)}>
        {EVERY.map((value) => (
          <OptionRow
            key={value}
            title={everyTitle(value)}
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
  restricted: 'This phone does not let Pocketop work in the background.',
  late: 'The widgets are read later than chosen. It seems that this phone holds Pocketop back.',
} as const;

/** What holds the next reading back, and when the last one was. Nothing while nothing is read. */
export function HeldBack() {
  const { every, tell } = useSettings();
  const { saver, held, last } = useBackground();
  const now = useNow();
  if (!tell.on && (every === 0 || !phone.hasWidgets())) return null;
  return (
    <View style={styles.held}>
      {saver ? (
        <Text kind="paragraph" color="warning">
          The battery saver is on, so readings come late or not at all.
        </Text>
      ) : null}
      {held ? (
        <>
          <Text kind="paragraph" color="warning">
            {HELD[held]}
          </Text>
          <Button label="Open its settings in Android" kind="quiet" onPress={() => phone.openAppSettings()} />
        </>
      ) : null}
      {last === null ? null : (
        <Text kind="secondLine" color="textQuiet">
          {`All values were last read at ${when(last, now)}`}
        </Text>
      )}
    </View>
  );
}

const styles = StyleSheet.create({ held: { paddingHorizontal: space.margin, gap: 12 } });
