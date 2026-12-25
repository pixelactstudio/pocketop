// The bar of a tab of a machine: back to the list, its name that switches the machine, and the dots.
import { useRouter } from 'expo-router';
import { useState, type ReactNode } from 'react';

import { TopBar, type Live } from './bars.tsx';
import { IconButton } from './button.tsx';
import { useEntry } from './machine.tsx';
import { MachineMenu } from './machine-menu.tsx';
import { SwitchMachine } from './switch-machine.tsx';

export function MachineBar({ live, actions }: { live?: Live; actions?: ReactNode }) {
  const { machine } = useEntry();
  const router = useRouter();
  const [sheet, setSheet] = useState<'switch' | 'menu' | null>(null);
  const close = () => setSheet(null);
  return (
    <>
      <TopBar
        title={machine.name}
        onBack={() => router.back()}
        onSwitch={() => setSheet('switch')}
        live={live}
        actions={
          <>
            {actions}
            <IconButton icon="more" label="More" onPress={() => setSheet('menu')} />
          </>
        }
      />
      <SwitchMachine visible={sheet === 'switch'} onClose={close} />
      <MachineMenu visible={sheet === 'menu'} onClose={close} />
    </>
  );
}
