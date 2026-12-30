// The four tabs of a machine. A tab changes at once, and back leaves the machine.
import { Tabs as Router, type BottomTabBarProps } from 'expo-router/js-tabs';
import { StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { repeated } from '@pocketop/client/said.ts';

import { firingOn } from '@/lib/notifications';
import { useNotifications } from '@/notifications';
import { Tabs, type Tab } from '@/ui/bars';
import { useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { Covered, Rail, RAIL, useForm } from '@/ui/panes';
import { useTheme } from '@/ui/theme';

const ROUTES: Record<Tab, string> = { overview: 'index', history: 'history', running: 'running', alerts: 'alerts' };

export default function Layout() {
  const theme = useTheme();
  const rail = useForm().form === 'wide';
  const { bottom, left } = useSafeAreaInsets();
  return (
    <Rail value={rail ? RAIL + left : 0}>
      {/* As high as `Tabs` is at the bottom. */}
      <Covered value={rail ? 0 : Math.max(80, 56 + bottom)}>
        <Router
          backBehavior="none"
          screenOptions={{ headerShown: false, sceneStyle: { backgroundColor: theme.stage }, tabBarPosition: rail ? 'left' : 'bottom' }}
          tabBar={(props) => <Bar {...props} rail={rail} />}
        >
          {Object.values(ROUTES).map((name) => (
            <Router.Screen key={name} name={name} />
          ))}
        </Router>
      </Covered>
    </Rail>
  );
}

function Bar({ state, navigateToTab, rail }: BottomTabBarProps & { rail: boolean }) {
  const { machine } = useEntry();
  const firing = firingOn(useNotifications(), machine.fingerprint, useNow());
  const open = state.routes[state.index]!.name;
  const value = (Object.keys(ROUTES) as Tab[]).find((tab) => ROUTES[tab] === open) ?? 'overview';
  return (
    // At the bottom, the pages scroll below it.
    <View style={rail ? styles.rail : styles.over}>
      <Tabs
        rail={rail}
        value={value}
        alerts={{ count: repeated(firing).length, critical: firing[0]?.severity === 'critical' }}
        onChange={(tab) => {
          const route = state.routes.find((one) => one.name === ROUTES[tab]);
          if (route) navigateToTab(route.key);
        }}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  over: { position: 'absolute', left: 0, right: 0, bottom: 0 },
  rail: { flexDirection: 'row' },
});
