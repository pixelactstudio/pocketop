import { Stack } from 'expo-router';

import { MachineRoute } from '@/ui/machine';
import { useReducedMotion } from '@/ui/motion';

/** Everything below has a machine, which `useEntry` gives. */
export default function MachineLayout() {
  const still = useReducedMotion();
  return (
    <MachineRoute>
      <Stack screenOptions={{ headerShown: false, animation: still ? 'fade' : 'slide_from_right' }} />
    </MachineRoute>
  );
}
