import { NativeModule, requireNativeModule } from 'expo';

import type { NativeLink } from '../../src/lib/transport.ts';

declare class PocketopLink extends NativeModule<{
  onMessage: (event: { id: number; text: string }) => void;
  onClosed: (event: { id: number; reason: string }) => void;
}> {
  /**
   * Connects, checks the certificate and answers the challenge: with `code` to pair, which
   * creates the key if there is none, or with `device`. Everything after that arrives in `onMessage`.
   */
  open: NativeLink['open'];
  send: NativeLink['send'];
  handled: NativeLink['handled'];
  close: NativeLink['close'];
  deleteKey(key: string): Promise<void>;
}

export default requireNativeModule<PocketopLink>('PocketopLink');
