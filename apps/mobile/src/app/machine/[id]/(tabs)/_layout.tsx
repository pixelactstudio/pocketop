// The four tabs of a machine. A tab changes at once, and back leaves the machine.
import { Tabs as Router, type BottomTabBarProps } from 'expo-router/js-tabs';
import { StyleSheet, View } from 'react-native';
import { repeated } from '@pocketop/client/said.ts';

import { firingOn } from '@/lib/notifications';
import { useNotifications } from '@/notifications';
import { Tabs, type Tab } from '@/ui/bars';
import { useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { useTheme } from '@/ui/theme';

const ROUTES: Record<Tab, string> = { overview: 'index', history: 'history', running: 'running', alerts: 'alerts' };

export default function Layout() {
  const theme = useTheme();
  return (
    <Router
      backBehavior="none"
      screenOptions={{ headerShown: false, sceneStyle: { backgroundColor: theme.stage } }}
      tabBar={(props) => <Bar {...props} />}
    >
      {Object.values(ROUTES).map((name) => (
        <Router.Screen key={name} name={name} />
      ))}
    </Router>
  );
}

function Bar({ state, navigateToTab }: BottomTabBarProps) {
  const { machine } = useEntry();
  const firing = firingOn(useNotifications(), machine.fingerprint, useNow());
  const open = state.routes[state.index]!.name;
  const value = (Object.keys(ROUTES) as Tab[]).find((tab) => ROUTES[tab] === open) ?? 'overview';
  return (
    // The pages scroll below it.
    <View style={styles.over}>
      <Tabs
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

const styles = StyleSheet.create({ over: { position: 'absolute', left: 0, right: 0, bottom: 0 } });
