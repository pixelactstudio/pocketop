// How often this phone reads the values for the widgets by itself, and what holds it back.
import { useState } from 'react';

import phone, { type Background } from '../../modules/pocketop-phone/index.ts';
import { DEFAULTS, EVERY, everyTitle } from '../lib/settings.ts';
import { changeSettings, useSettings } from '../settings.ts';
import { OptionRow } from './alerts.tsx';
import { useBack } from './use-back.ts';

/** Looks again whenever somebody comes back, such as from the settings of Android. */
export function useBackground(): Background {
  const [background, setBackground] = useState(() => phone.background());
  useBack(() => setBackground(phone.background()));
  return background;
}

/** One choice for all widgets, on the page Widgets and where one is set up. */
export function EveryChoices({ onChosen }: { onChosen?: () => void }) {
  const { every } = useSettings();
  return EVERY.map((value) => (
    <OptionRow
      key={value}
      title={everyTitle(value)}
      second={value === DEFAULTS.every ? 'Comes with the app' : undefined}
      chosen={value === every}
      onPress={() => {
        changeSettings({ every: value });
        onChosen?.();
      }}
    />
  ));
}
