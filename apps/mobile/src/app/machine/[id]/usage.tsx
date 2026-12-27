// The two switches of one machine: whether it sends usage data and crash reports.
import { useEffect } from 'react';
import { StyleSheet, View } from 'react-native';

import { isOn, machineLine, offInFile } from '@/lib/machine-telemetry';
import { readMachinesAgain, useMachineSwitches, wishFor } from '@/machine-telemetry';
import { useMachineState } from '@/machines';
import { useEntry } from '@/ui/machine';
import { MachinePage, MayNot, OldMachine } from '@/ui/page';
import { ListRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

const ROWS = [
  { which: 'usage', icon: 'monitoring', title: 'Usage data' },
  { which: 'crashes', icon: 'warning', title: 'Crash reports' },
] as const;

export default function Usage() {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection);
  const id = machine.fingerprint;
  // Missing while the page of a removed machine slides away.
  const known = useMachineSwitches().find(({ entry }) => entry.machine.fingerprint === id)?.known;
  useEffect(readMachinesAgain, []);

  if (!known) return null;
  if (known.old) {
    return (
      <MachinePage title="Usage data" state={state}>
        <OldMachine
          says="The version there is older than usage data and crash reports, and sends nothing. After an update, you can change that here."
          state={state}
        />
      </MachinePage>
    );
  }
  const mayNot = known.may === false && ROWS.some(({ which }) => !isOn(which, known));
  return (
    <MachinePage title="Usage data" state={state}>
      <Sheet>
        <View>
          <Text kind="paragraph" color="textQuiet" style={styles.says}>
            {known.wish ? 'Pending: the machine gets this as soon as it is connected.' : machineLine(known)}
          </Text>
          {ROWS.map(({ which, icon, title }) => {
            const on = isOn(which, known);
            const inFile = offInFile(which, known);
            return (
              <ListRow
                key={which}
                icon={icon}
                title={title}
                second={inFile ? 'Off in the config file of the machine' : undefined}
                toggle={{
                  on,
                  disabled: !on && (inFile || known.may === false),
                  onChange: (to) => wishFor(id, { [which]: to }),
                }}
              />
            );
          })}
          {ROWS.some(({ which }) => offInFile(which, known)) ? (
            <Text kind="secondLine" color="textQuiet" style={styles.note}>
              What is off in the config file can only be turned on there, on the machine itself.
            </Text>
          ) : null}
        </View>
        {mayNot ? <MayNot missing="settings" state={state} title="This phone may not turn this on" /> : null}
      </Sheet>
    </MachinePage>
  );
}

const styles = StyleSheet.create({
  says: { paddingHorizontal: space.margin, paddingTop: 8, paddingBottom: 12 },
  note: { paddingHorizontal: space.margin, paddingTop: 4 },
});
