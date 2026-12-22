import { useColorScheme } from 'react-native';

const light = {
  page: '#f9f9f9',
  surface: '#ffffff',
  ink: '#191919',
  muted: '#666666',
  line: '#e7e7e7',
  /** For text and icons that can be pressed. */
  accent: '#1b64be',
  onAccent: '#ffffff',
  /** Behind something selected. */
  tint: '#e3effd',
  ripple: 'rgba(0,0,0,0.10)',
  /** Fixed colors for lines in graphs. The first two are easy to tell apart for everyone. */
  first: '#257de0',
  second: '#f47230',
  good: '#0aac23',
  warning: '#fbb315',
  critical: '#dc3c3d',
  /** Text on the page about something critical. */
  danger: '#b3261e',
};

const dark: typeof light = {
  page: '#0b0b0b',
  surface: '#191919',
  ink: '#efefef',
  muted: '#9c9c9c',
  line: '#303030',
  accent: '#84b9f3',
  onAccent: '#0b0b0b',
  tint: '#0f2f57',
  ripple: 'rgba(255,255,255,0.14)',
  first: '#338ced',
  second: '#e76624',
  good: '#0aac23',
  warning: '#fbb315',
  critical: '#dc3c3d',
  danger: '#f2908a',
};

export type Colors = typeof light;

export function useColors(): Colors {
  return useColorScheme() === 'dark' ? dark : light;
}
