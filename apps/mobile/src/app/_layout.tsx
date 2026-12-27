import {
  DarkTheme,
  DefaultTheme,
  ErrorBoundary as Shown,
  Stack,
  ThemeProvider,
  type ErrorBoundaryProps,
} from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { useEffect } from 'react';
import { AppState, StyleSheet } from 'react-native';
import { GestureHandlerRootView } from 'react-native-gesture-handler';

import { Lock } from '@/lock';
import { followMachineTelemetry } from '@/machine-telemetry';
import { connectWhileOpen, getMachines } from '@/machines';
import { followWhileOpen } from '@/notifications';
import { askWhenOpen, pagesAreThere } from '@/open';
import { feedWidgetsWhileOpen } from '@/phone';
import { getSettings, useSettings } from '@/settings';
import { reportCrash, startTelemetry } from '@/telemetry';
import { Consent } from '@/ui/consent';
import { useReducedMotion } from '@/ui/motion';
import { ThemeSetting, useScheme, useTheme } from '@/ui/theme';
import { touched } from '@/ui/touched';
import { updateWhileOpen } from '@/update';

import phone from '../../modules/pocketop-phone';

/** A page that broke while it was drawn is a crash too, which React catches. */
export function ErrorBoundary(props: ErrorBoundaryProps) {
  useEffect(() => reportCrash(props.error), [props.error]);
  return <Shown {...props} />;
}

/** Going back from a screen that a link opened leads to the list of machines. */
export const unstable_settings = { anchor: 'index' };

export default function Layout() {
  useEffect(connectWhileOpen, []);
  useEffect(followMachineTelemetry, []);
  useEffect(startTelemetry, []);
  // While the app is open, the bell says it.
  useEffect(() => followWhileOpen(() => {}), []);
  useEffect(feedWidgetsWhileOpen, []);
  useEffect(updateWhileOpen, []);
  // Who comes back is there as well.
  useEffect(() => {
    const subscription = AppState.addEventListener('change', touched);
    return () => subscription.remove();
  }, []);
  return (
    <GestureHandlerRootView style={styles.fill} onTouchStart={touched}>
      <ThemeSetting value={useSettings().theme}>
        <Pages />
      </ThemeSetting>
    </GestureHandlerRootView>
  );
}

function Pages() {
  const scheme = useScheme();
  const theme = useTheme();
  const still = useReducedMotion();
  const base = scheme === 'dark' ? DarkTheme : DefaultTheme;
  return (
    <ThemeProvider value={{ ...base, colors: { ...base.colors, background: theme.stage, card: theme.stage } }}>
      {/* The bar of the phone follows the theme of the app, which can differ from that of the phone. */}
      <StatusBar style={scheme === 'dark' ? 'light' : 'dark'} />
      <Lock>
        <PagesAreThere />
        {/* Every page draws its own bar. It comes from the right and goes back the same way. */}
        <Stack screenOptions={{ headerShown: false, animation: still ? 'fade' : 'slide_from_right' }}>
          {/* Every part in all kinds, only while developing. */}
          <Stack.Protected guard={__DEV__}>
            <Stack.Screen name="dev/parts" />
          </Stack.Protected>
        </Stack>
        <Consent />
      </Lock>
    </ThemeProvider>
  );
}

/** Links that arrived behind the lock can open now. */
function PagesAreThere() {
  useEffect(pagesAreThere, []);
  // Android asks once. That is after pairing, but for machines from before this app had messages it
  // is here.
  useEffect(() => {
    if (getMachines().length > 0 && getSettings().tell.on && phone.messages().canAsk) {
      askWhenOpen(() => phone.askForMessages().catch(console.warn));
    }
  }, []);
  return null;
}

const styles = StyleSheet.create({ fill: { flex: 1 } });
