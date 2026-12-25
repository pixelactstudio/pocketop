// The lock with the fingerprint. Kotlin knows whether the app is locked, and covers it until the
// page of the lock is there: see Lock.kt of modules/pocketop-phone.
import { useEffect, useState, type PropsWithChildren } from 'react';
import { AppState, BackHandler, Modal } from 'react-native';

import phone from '../modules/pocketop-phone/index.ts';
import { useLocked } from './locking.ts';
import { unlocked } from './open.ts';
import { Locked } from './ui/locked.tsx';

const unlock = () => void phone.unlock('Unlock Pocketop').catch(console.warn);

/** Asks once by itself. After that, the button does. */
function Asking({ onShown }: { onShown?: () => void }) {
  useEffect(() => {
    onShown?.();
    if (AppState.currentState === 'active') return unlock();
    const subscription = AppState.addEventListener('change', (state) => {
      if (state !== 'active') return;
      subscription.remove();
      unlock();
    });
    return () => subscription.remove();
  }, [onShown]);
  return <Locked onUnlock={unlock} />;
}

const shown = () => void phone.lockShown();

/**
 * Stands around all pages. At the start, they do not exist before the app is unlocked. When it is
 * locked again later, they stay as they are below a window that covers them, and their sheets too.
 */
export function Lock({ children }: PropsWithChildren) {
  const locked = useLocked();
  const [isOpen, setOpen] = useState(!locked);
  if (!locked && !isOpen) setOpen(true);
  useEffect(() => {
    if (!locked) unlocked();
  }, [locked]);
  if (!isOpen) return <Asking onShown={shown} />;
  return (
    <>
      {children}
      <Modal
        visible={locked}
        statusBarTranslucent
        navigationBarTranslucent
        onShow={shown}
        onRequestClose={() => BackHandler.exitApp()}
      >
        <Asking />
      </Modal>
    </>
  );
}
