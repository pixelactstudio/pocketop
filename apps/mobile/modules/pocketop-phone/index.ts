import { NativeModule, requireNativeModule } from 'expo';

import type { AndroidMessage, Channel, Tap } from '../../src/lib/messages.ts';

export type Allowed = {
  /** Messages of this app may be shown. */
  allowed: boolean;
  /** Android can still ask the person for that. It does so once. */
  canAsk: boolean;
  /** The kinds that the person has turned off in Android. */
  blocked: Channel[];
};

export type Background = {
  /**
   * What holds the app back: it was forbidden to use the battery in the background, the battery saver
   * is on, or the phone put it to sleep in the last two days because it was hardly used.
   */
  held: 'restricted' | 'saver' | 'asleep' | null;
  /** The last reading in the background. */
  last: number | null;
};

export type WidgetSetup = {
  /** The ones that need a machine. Only `graph` shows one of several values. */
  kind: 'machine' | 'graph' | 'battery' | 'all' | 'alerts';
  /** What was chosen before, or null. */
  machine: string | null;
  shows: string | null;
};

type Events = {
  /** A message was answered with "Ignore for a day". It is in `ignored()`. */
  onIgnored: () => void;
  /** `isLocked()` is another one. */
  onLock: () => void;
};

/** Everything here also works without a screen, except for what needs the person. */
declare class PocketopPhone extends NativeModule<Events> {
  /**
   * Whether this phone wants messages, and has machines at all. With machines, and messages or a
   * widget, Android starts the task `PocketopReading` every so many minutes while the app is not on
   * the screen. With zero, it only does so after a tap on the time of a widget.
   */
  setReading(tells: boolean, hasMachines: boolean, minutes: number): void;
  /** The app has left the screen. `isFresh` when all machines were just seen: then a turn begins. */
  appLeft(isFresh: boolean): void;
  background(): Background;
  /** Opens the page of the phone that can change what `background` says. */
  openBackgroundSettings(): void;

  messages(): Allowed;
  /** Asks, unless it was asked before. Says whether messages are allowed then. */
  askForMessages(): Promise<boolean>;
  /** Opens the page of Android, of the whole app or of one kind. */
  openMessageSettings(channel: Channel | null): void;
  showMessages(messages: AndroidMessage[]): void;
  /** Takes away all but these. The keys are from `messageKey`. */
  keepMessages(keys: string[]): void;
  /** What was ignored on a message, until `forgetIgnored` says that it is saved. */
  ignored(): Tap[];
  forgetIgnored(ids: string[]): void;

  /** The phone has a screen lock. Without one, there is nothing to ask for. */
  canLock(): boolean;
  /** For the start, with what the settings say. The same answer as `isLocked`. */
  startLock(on: boolean, minutes: number, hides: boolean): boolean;
  isLocked(): boolean;
  /** `minutes` is how long the app may be away. `hides` is for recent apps and screenshots. */
  setLock(on: boolean, minutes: number, hides: boolean): Promise<void>;
  /** The page of the lock is on the screen, so the cover of Android can go. */
  lockShown(): Promise<void>;
  /** Asks for the fingerprint, the face or the lock of the phone. */
  unlock(title: string): Promise<boolean>;

  copy(text: string): Promise<void>;
  /** A short vibration that says yes. Follows the settings of the phone. */
  tick(): Promise<void>;

  /** A `WidgetData` as text. Draws the widgets that show something else then. */
  setWidgets(text: string): Promise<void>;
  /** Null when no widget of this app has that number. */
  widget(id: number): WidgetSetup | null;
  /** Any of this app is on the home screen. */
  hasWidgets(): boolean;
  /** The machines whose memory a widget shows. */
  memoryWidgets(): string[];
  saveWidget(id: number, machine: string, shows: string): Promise<void>;
  /** Back to where the person came from, such as the home screen. */
  leave(): Promise<void>;
}

type Emitter = 'addListener' | 'removeListener' | 'removeAllListeners' | 'emit' | 'listenerCount';
export type Phone = Omit<PocketopPhone, Emitter> & {
  addListener(event: keyof Events, listener: () => void): { remove(): void };
};

const phone: Phone = requireNativeModule<PocketopPhone>('PocketopPhone');
export default phone;
