// What this phone and the machines send to the makers of Pocketop.
import collected from '@pocketop/telemetry/collected.json' with { type: 'json' };
import { useRouter } from 'expo-router';
import { useEffect } from 'react';
import { StyleSheet, View } from 'react-native';

import { anyOn, machineLine, wishForAll } from '@/lib/machine-telemetry';
import { choose, switches, type Switches } from '@/lib/telemetry';
import { readMachinesAgain, useMachineSwitches, wishFor } from '@/machine-telemetry';
import { changeConsent, useConsent, usePhoneNumber } from '@/telemetry';
import { useGoBack } from '@/ui/choosing';
import { TopBar } from '@/ui/bars';
import { Page } from '@/ui/page';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useBack } from '@/ui/use-back';

export default function Usage() {
  const router = useRouter();
  const back = useGoBack();
  const on = switches(useConsent());
  const number = usePhoneNumber();
  const machines = useMachineSwitches();
  useEffect(readMachinesAgain, []);
  useBack(readMachinesAgain);

  const turn = (parts: Partial<Switches>) => changeConsent((before) => choose(before, parts));
  const any = machines.some(({ known }) => anyOn(known));
  const canTurnOn = machines.some(({ known }) => Object.keys(wishForAll(true, known)).length > 0);
  const turnAll = (to: boolean) => {
    for (const { entry, known } of machines) wishFor(entry.machine.fingerprint, wishForAll(to, known));
  };

  return (
    <Page top={<TopBar title="Usage data" onBack={back} />}>
      <Sheet>
        <View>
          <Text kind="paragraph" color="textQuiet" style={styles.says}>
            {/* In the question, a sentence before this one says who they are. */}
            {`${collected.why.replace(/^They/, 'Usage data and crash reports')} ${collected.safe}`}
          </Text>
          <SectionTitle title="This phone" />
          <ListRow
            icon="monitoring"
            title="Usage data"
            toggle={{ on: on.usage, onChange: (usage) => turn({ usage }) }}
          />
          <ListRow
            icon="warning"
            title="Crash reports"
            toggle={{ on: on.crashes, onChange: (crashes) => turn({ crashes }) }}
          />
          {number ? (
            <Text kind="secondLine" color="textQuiet" selectable style={styles.item}>
              {`The random number of this phone is ${number}. We need it to show or delete what we have. Turning both off throws it away.`}
            </Text>
          ) : null}
        </View>
        {machines.length > 0 ? (
          <View>
            <SectionTitle title="Machines" />
            <ListRow
              icon="machine"
              title="All machines"
              second={any ? 'On for at least one' : canTurnOn ? 'Off for all' : 'This phone cannot turn them on'}
              toggle={{ on: any, disabled: !any && !canTurnOn, onChange: turnAll }}
            />
            {machines.map(({ entry: { machine }, known }) => (
              <ListRow
                key={machine.fingerprint}
                icon="machine"
                title={machine.name}
                second={machineLine(known)}
                onPress={() =>
                  router.push({ pathname: '/machine/[id]/usage', params: { id: machine.fingerprint } })
                }
              />
            ))}
          </View>
        ) : null}
        <View>
          <SectionTitle title="What is collected" />
          {collected.collected
            .filter(({ from }) => from.includes('app') || from.includes('service'))
            .map(({ id, label, text }) => (
              <View key={id} style={styles.item}>
                <Text kind="rowName">{label}</Text>
                <Text kind="secondLine" color="textQuiet">
                  {text}
                </Text>
              </View>
            ))}
        </View>
        <View>
          <SectionTitle title="Never collected" />
          {collected.never.map((line) => (
            <Text key={line} kind="paragraph" color="textQuiet" style={styles.item}>
              {line}
            </Text>
          ))}
        </View>
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({
  says: { paddingHorizontal: space.margin, paddingTop: 8, paddingBottom: 12 },
  item: { paddingHorizontal: space.margin, paddingVertical: 6, gap: 1 },
});
