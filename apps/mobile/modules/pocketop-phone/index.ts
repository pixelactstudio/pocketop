import { NativeModule, requireNativeModule } from 'expo';

import type { Fold } from '../../src/lib/form.ts';
import type { AndroidMessage, Channel, Tap } from '../../src/lib/messages.ts';
import type { Problem } from '../../src/lib/update.ts';
import type { WidgetKind, WidgetThere } from '../../src/lib/widget-setup.ts';

export type Allowed = {
  /** Messages of this app may be shown. */
  allowed: boolean;
  /** Android can still ask the person for that. It does so once. */
  canAsk: boolean;
  /** The kinds that the person has turned off in Android. */
  blocked: Channel[];
};

export type Background = {
  /** The battery saver is on and counts for this app. Then readings come late or not at all. */
  saver: boolean;
  /**
   * What else holds the readings back. `restricted`: the person has forbidden it in Android, which
   * also stops the notifications. `late`: three readings for the widgets in a row came more than
   * twice as late as chosen, by day and without the battery saver. Never `late` without a widget,
   * with zero minutes, or while the battery saver is on.
   */
  held: 'restricted' | 'late' | null;
  /** When all values were read the last time, by the open app or in the background. */
  last: number | null;
  /**
   * With `late`: the longest time between two of those late readings, in milliseconds. A night counts
   * from 8 o'clock on. Otherwise null.
   */
  gap: number | null;
};

export type WidgetSetup = {
  /** All but `all` and `alerts` need a machine. */
  kind: WidgetKind;
  /** What was chosen before, or null. */
  machine: string | null;
  /** One of `Shows`. Only counts for `graph`, `number` and `programs`. */
  shows: string | null;
  /** The services and containers, in their order: see `pickOf`. Only for `services`. */
  picked: string[];
};

export type Updating = {
  /**
   * `confirm`: the download is there, and the dialog of Android has to be opened or answered.
   * `confirmed`: the person agreed, and Android ends the app in a moment to install it.
   */
  step: 'idle' | 'downloading' | 'installing' | 'confirm' | 'confirmed';
  /** The one on its way, or the last one that did not happen. Null when there is neither. */
  version: string | null;
  /** Bytes of the download. Both are zero until it has begun. */
  done: number;
  total: number;
  /**
   * Why the last update did not happen, while `step` is `idle`. Also after a new start of the app,
   * until the next try.
   */
  problem: Problem | null;
};

type Events = {
  /** `fold()` says something else. */
  onFold: () => void;
  /** A message was answered with "Ignore for a day". It is in `ignored()`. */
  onIgnored: () => void;
  /** `isLocked()` is another one. */
  onLock: () => void;
  /** The network of the phone changed, and with it maybe `hasTailscale()`. */
  onNetwork: () => void;
  /** `updating()` says something else. */
  onUpdate: () => void;
};

/** Everything here also works without a screen, except for what needs the person. */
declare class PocketopPhone extends NativeModule<Events> {
  /**
   * Whether this phone wants messages, and has machines at all. Then Android starts the task
   * `PocketopReading` while the app is not on the screen: for the alerts every 15 minutes, and for
   * the values of the widgets every so many `minutes`, in the same turn when both are due. With zero,
   * the values are only read after a tap on the time of a widget.
   */
  setReading(tells: boolean, hasMachines: boolean, minutes: number): void;
  /**
   * The app has left the screen. What was just seen of all machines, the values of the widgets or
   * only the alerts, is not read again before its next turn.
   */
  appLeft(hasValues: boolean, hasAlerts: boolean): void;
  /** Can change while the app is not on the screen. */
  background(): Background;
  /** The page of this app in the settings of Android, where its battery is. For `held`. */
  openAppSettings(): void;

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

  /**
   * The fold in the window of the app, or null without one. It is known a moment after the app is on
   * the screen.
   */
  fold(): Fold | null;

  /**
   * True once after the activity was started anew, and not the app: for another density, as between
   * the two screens of some foldables. JavaScript lived through it.
   */
  restarted(): boolean;
  /** How many links were tapped while the app was there. */
  links(): number;

  /** The phone has a screen lock. Without one, there is nothing to ask for. */
  canLock(): boolean;
  /** Where the person can set one up. */
  openSecuritySettings(): void;
  /** For the start, with what the settings say. The same answer as `isLocked`. */
  startLock(on: boolean, minutes: number, hides: boolean): boolean;
  isLocked(): boolean;
  /**
   * `minutes` is how long the app may be away. When it was closed, it is always locked. `hides` takes
   * its picture out of the recent apps, and only counts while the lock is on.
   */
  setLock(on: boolean, minutes: number, hides: boolean): Promise<void>;
  /** On Android 12 and older, `hides` also forbids screenshots. The same all the time. */
  hidingForbidsScreenshots(): boolean;
  /** The page of the lock is on the screen, so the cover of Android can go. */
  lockShown(): Promise<void>;
  /** Asks for the fingerprint, the face or the lock of the phone. */
  unlock(title: string): Promise<boolean>;

  /** Tailscale is connected on this phone, and this app goes through it. */
  hasTailscale(): boolean;
  /** Opens the Tailscale app, or the page to get it. */
  openTailscale(): void;

  /** Android lets this app install apps. */
  canInstall(): boolean;
  /** The page of Android where the person can allow it. */
  openInstallSettings(): void;
  /**
   * Downloads that release, compares its checksum and hands it to Android. Does nothing while an
   * update is on its way.
   */
  update(version: string): void;
  updating(): Updating;
  /** Opens the dialog of Android. False when the app is not on the screen or nothing waits for it. */
  confirmUpdate(): Promise<boolean>;

  /** `hidden` keeps the text out of the preview that Android shows. */
  copy(text: string, hidden: boolean): Promise<void>;
  /** A short vibration that says yes. Follows the settings of the phone. */
  tick(): Promise<void>;
  /** While it is true, the screen does not turn off by itself. Ends with the page of the app. */
  keepScreenOn(on: boolean): Promise<void>;

  /** A `WidgetData` as text. Draws the widgets that show something else then. */
  setWidgets(text: string): Promise<void>;
  /** Null when no widget of this app has that number. */
  widget(id: number): WidgetSetup | null;
  /** Any of this app is on the home screen. */
  hasWidgets(): boolean;
  /** What each widget with a machine is set to. */
  widgetsThere(): WidgetThere[];
  /** The kind of every widget on the home screen. */
  widgetKinds(): WidgetKind[];
  /** `picked` stays empty for all but `services`. The widget is read a moment later. */
  saveWidget(id: number, machine: string, shows: string, picked: string[]): Promise<void>;
  /** Back to where the person came from, such as the home screen. */
  leave(): Promise<void>;
}

type Emitter = 'addListener' | 'removeListener' | 'removeAllListeners' | 'emit' | 'listenerCount';
export type Phone = Omit<PocketopPhone, Emitter> & {
  addListener(event: keyof Events, listener: () => void): { remove(): void };
};

const phone: Phone = requireNativeModule<PocketopPhone>('PocketopPhone');
export default phone;
