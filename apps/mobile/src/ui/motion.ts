// Everything starts fast and ends softly. With reduced motion, things fade and nothing moves.
import { Easing } from 'react-native-reanimated';

export const EASE = Easing.out(Easing.cubic);

export const MS = {
  /** Chips and segments change in place. */
  change: 150,
  page: 300,
  sheetIn: 300,
  sheetOut: 250,
  /** The number and the graph turn into the next ones. */
  turn: 300,
  /** The code becomes the machine. */
  arrive: 900,
  /** One value a second. */
  value: 1000,
  /** A fade when motion is reduced. */
  fade: 150,
} as const;

export { useReducedMotion } from 'react-native-reanimated';
