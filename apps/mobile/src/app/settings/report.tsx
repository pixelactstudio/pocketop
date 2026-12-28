// "Report a problem": says what is filled in, then opens the form on GitHub in the browser.
import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { Linking, Platform, StyleSheet, View } from 'react-native';

import { issueLink, servicesOf, type There } from '@/lib/problem-report';
import { getMachines } from '@/machines';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { Page } from '@/ui/page';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { INSTALLED } from '@/update';

const ANDROID = `Android ${(Platform.constants as { Release?: string }).Release ?? Platform.Version}`;

export default function Report() {
  const router = useRouter();
  const machines = useServices();
  return (
    <Page top={<TopBar title="Report a problem" onBack={() => router.back()} />}>
      <Sheet>
        <Text kind="paragraph" color="textQuiet" style={styles.text}>
          This opens a new issue on GitHub in the browser. You write what happened there. Anyone can read it.
        </Text>
        <View>
          <SectionTitle title="Filled in for you" />
          <FactRow name="App" value={INSTALLED} />
          <FactRow name="Phone" value={ANDROID} />
          {servicesOf(machines).map(([kind, versions]) => (
            <FactRow key={kind} name={`Service on ${kind}`} value={versions} />
          ))}
          <Text kind="secondLine" color="textQuiet" style={styles.note}>
            No names of machines, no addresses and no programs.
          </Text>
        </View>
        <View style={styles.text}>
          <Button
            label="Go on to GitHub"
            onPress={() => Linking.openURL(issueLink({ app: INSTALLED, android: ANDROID, machines })).catch(console.warn)}
          />
        </View>
      </Sheet>
    </Page>
  );
}

/** The version of Pocketop on each machine that is connected. */
function useServices(): There[] {
  const [found, setFound] = useState<There[]>([]);
  useEffect(() => {
    let current = true;
    const online = getMachines().filter(({ connection }) => connection.state.status === 'online');
    Promise.all(online.map(({ connection }) => connection.status().catch(() => null))).then((all) => {
      if (current) setFound(all.filter((one) => one !== null));
    }, console.warn);
    return () => {
      current = false;
    };
  }, []);
  return found;
}

const styles = StyleSheet.create({
  text: { paddingHorizontal: space.margin },
  note: { paddingHorizontal: space.margin, paddingTop: 8 },
});
