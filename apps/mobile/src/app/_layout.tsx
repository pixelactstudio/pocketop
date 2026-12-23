import { DarkTheme, DefaultTheme, Stack, ThemeProvider } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { useEffect } from 'react';
import { useColorScheme } from 'react-native';

import { connectWhileOpen } from '@/machines';
import { useColors } from '@/ui/theme';

export { ErrorBoundary } from 'expo-router';

/** Going back from a screen that a link opened leads to the list of machines. */
export const unstable_settings = { anchor: 'index' };

export default function Layout() {
  const base = useColorScheme() === 'dark' ? DarkTheme : DefaultTheme;
  const colors = useColors();
  useEffect(connectWhileOpen, []);

  return (
    <ThemeProvider
      value={{
        ...base,
        colors: {
          primary: colors.accent,
          background: colors.page,
          card: colors.page,
          text: colors.ink,
          border: colors.line,
          notification: colors.critical,
        },
      }}
    >
      <StatusBar style="auto" />
      <Stack screenOptions={{ headerShadowVisible: false }}>
        <Stack.Screen name="index" options={{ title: 'Machines' }} />
        <Stack.Screen name="pair" options={{ title: 'Add a machine' }} />
        <Stack.Screen name="machine/[id]/(tabs)" options={{ title: '' }} />
        <Stack.Screen name="machine/[id]/edit" options={{ title: 'Edit machine' }} />
        <Stack.Screen name="machine/[id]/app" options={{ title: '' }} />
        <Stack.Screen name="machine/[id]/process" options={{ title: 'Process' }} />
        <Stack.Screen name="machine/[id]/service" options={{ title: 'Service' }} />
        <Stack.Screen name="machine/[id]/rules" options={{ title: 'Alert rules' }} />
        <Stack.Screen name="machine/[id]/rule" options={{ title: 'Alert rule' }} />
        <Stack.Screen name="machine/[id]/receivers" options={{ title: 'Receivers' }} />
        <Stack.Screen name="machine/[id]/receiver" options={{ title: 'Receiver' }} />
      </Stack>
    </ThemeProvider>
  );
}
