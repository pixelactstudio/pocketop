import { createContext, use } from 'react';
import { useColorScheme, type TextStyle } from 'react-native';

// The new look. Names and values are those of the variables and text styles of the design.

const dark = {
  stage: '#141414',
  sheet: '#1f1f1f',
  raised: '#2d2d2d',
  segment: '#3e3e3e',
  pressed: '#282828',
  track: '#353535',
  line: '#2a2a2a',
  grid: '#232323',
  veil: '#00000099',
  text: '#fafafa',
  textQuiet: '#a9a9a9',
  textFaint: '#939393',
  chevron: '#6f6f6f',
  mark: '#d2d2d2',
  chosen: '#fafafa',
  onChosen: '#151515',
  accent: '#58a0f2',
  accentSecond: '#c7dff8',
  fadeFrom: '#58a0f24d',
  fadeTo: '#58a0f200',
  old: '#7c7c7c',
  oldFrom: '#7c7c7c33',
  oldTo: '#7c7c7c00',
  layer1: '#6cadf7',
  layer2: '#4f91df',
  layer3: '#3a78c1',
  layer4: '#2d63a1',
  layer5: '#234e7f',
  layerRest: '#1c385a',
  logo1: '#c4d9f9',
  logo2: '#6cadf7',
  logo3: '#3179db',
  warning: '#f0b23c',
  warningFill: '#f0b23c',
  critical: '#fb756b',
  live: '#46c97f',
  badgeWarning: '#f0b23c',
  onBadgeWarning: '#171614',
  badgeCritical: '#fb756b',
  onBadgeCritical: '#171614',
  criticalTint: '#fb756b24',
  charging: '#46c97f',
};

export type Theme = typeof dark;
export type Color = keyof Theme;

const light: Theme = {
  stage: '#f2f2f2',
  sheet: '#ffffff',
  raised: '#e2e2e2',
  segment: '#ffffff',
  pressed: '#e9e9e9',
  track: '#d6d6d6',
  line: '#e5e5e5',
  grid: '#eeeeee',
  veil: '#00000073',
  text: '#161616',
  textQuiet: '#5f5f5f',
  textFaint: '#6a6a6a',
  chevron: '#9a9a9a',
  mark: '#3c3c3c',
  chosen: '#161616',
  onChosen: '#ffffff',
  accent: '#1c69d0',
  accentSecond: '#0f3f80',
  fadeFrom: '#1f6fdb4d',
  fadeTo: '#1f6fdb00',
  old: '#8e8e8e',
  oldFrom: '#8e8e8e33',
  oldTo: '#8e8e8e00',
  layer1: '#1564c7',
  layer2: '#3179db',
  layer3: '#5591e4',
  layer4: '#76a8ed',
  layer5: '#99c0f5',
  layerRest: '#c4d9f9',
  logo1: '#99c0f5',
  logo2: '#5591e4',
  logo3: '#1564c7',
  warning: '#8a5600',
  warningFill: '#ac6800',
  critical: '#b82c23',
  live: '#178347',
  badgeWarning: '#f5b83d',
  onBadgeWarning: '#171614',
  badgeCritical: '#b82c23',
  onBadgeCritical: '#ffffff',
  criticalTint: '#b82c231a',
  charging: '#178347',
};

export const themes = { dark, light };

/** Follows the phone until the settings say something else. */
export const ThemeSetting = createContext<'system' | 'light' | 'dark'>('system');

export function useScheme(): 'light' | 'dark' {
  const setting = use(ThemeSetting);
  const system = useColorScheme();
  if (setting !== 'system') return setting;
  return system === 'dark' ? 'dark' : 'light';
}

export function useTheme(): Theme {
  return themes[useScheme()];
}

/** Parts of a whole, the largest first. Everything else is the rest. */
export const LAYERS = ['layer1', 'layer2', 'layer3', 'layer4', 'layer5', 'layerRest'] as const;

/** The same relation has the same step everywhere. */
export const space = {
  /** Between a sign and the word it belongs to. */
  sign: 4,
  /** Inside a small group. */
  inner: 8,
  /** Between a mark and its words. */
  mark: 12,
  /** Margin of the screen. A graph has none. */
  margin: 16,
  /** Above a group on the stage. */
  stage: 24,
  /** Between two groups on the sheet. */
  groups: 32,
} as const;

export const radius = {
  sheet: 28,
  /** Card of a note, field, result, command. */
  card: 16,
  /** Square of a mark, word of a rule. */
  mark: 12,
} as const;

const geist = (size: number, lineHeight: number, weight: '400' | '500' | '600', spacing = 0): TextStyle => ({
  fontFamily: 'Geist',
  fontSize: size,
  lineHeight,
  fontWeight: weight,
  letterSpacing: (size * spacing) / 100,
  includeFontPadding: false,
});

/** Digits of equal width, for numbers that change. */
const digits = (style: TextStyle): TextStyle => ({ ...style, fontVariant: ['tabular-nums'] });

const mono = (size: number, lineHeight: number): TextStyle => ({
  fontFamily: 'GeistMono',
  fontSize: size,
  lineHeight,
  includeFontPadding: false,
});

export const type = {
  number: digits(geist(48, 56, '600', -4)),
  title: geist(24, 32, '600', -1.5),
  bar: geist(20, 28, '600', -1),
  figure: digits(geist(24, 30, '600', -2)),
  section: geist(18, 24, '600', -1),
  headlineName: geist(17, 22, '500', -0.5),
  rowName: geist(16, 22, '500', -0.5),
  rowValue: digits(geist(16, 22, '600', -0.5)),
  button: geist(16, 24, '600', -0.5),
  alertLine: digits(geist(15, 20, '500', -0.25)),
  paragraph: geist(16, 24, '400'),
  text: digits(geist(14, 20, '400')),
  textMedium: digits(geist(14, 20, '500')),
  textStrong: digits(geist(14, 20, '600')),
  secondLine: digits(geist(13, 18, '400')),
  secondLineMedium: digits(geist(13, 18, '500')),
  small: digits(geist(12, 16, '400')),
  smallMedium: digits(geist(12, 16, '500')),
  circle: digits(geist(18, 24, '600', -2)),
  circleSmall: digits(geist(14, 18, '600', -2)),
  logLine: mono(13, 18),
  logTime: mono(12, 16),
  welcome: geist(32, 38, '600', -2.5),
};
