// Keeps the screen on while live values are looked at, for those who have chosen that.
import { useIsFocused } from 'expo-router';
import { useEffect } from 'react';

import phone from '../../modules/pocketop-phone/index.ts';
import { useSettings } from '../settings.ts';

/** The parts on the screen that want it on. */
let wanted = 0;

const want = (by: 1 | -1) => {
  const before = wanted;
  wanted += by;
  if ((before === 0) !== (wanted === 0)) phone.keepScreenOn(wanted > 0).catch(console.warn);
};

/** `always` also without the setting. */
export function useAwake(on: boolean, always = false): void {
  const focused = useIsFocused();
  const { awake } = useSettings();
  const wants = on && focused && (awake || always);
  useEffect(() => {
    if (!wants) return;
    want(1);
    return () => want(-1);
  }, [wants]);
}
