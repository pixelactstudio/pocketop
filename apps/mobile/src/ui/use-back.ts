import { useEffect, useEffectEvent, useSyncExternalStore } from 'react';
import { AppState } from 'react-native';

/** Looks again when the person comes back, such as from the settings of Android. */
export function useBack(look: () => void): void {
  const again = useEffectEvent(look);
  useEffect(() => {
    const subscription = AppState.addEventListener('change', (state) => {
      if (state === 'active') again();
    });
    return () => subscription.remove();
  }, []);
}

function follow(listener: () => void): () => void {
  const subscription = AppState.addEventListener('change', listener);
  return () => subscription.remove();
}

/** The app is on the screen, although it may be locked. */
export const useActive = (): boolean => useSyncExternalStore(follow, () => AppState.currentState === 'active');
