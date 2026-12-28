import { useIsFocused, useRouter } from 'expo-router';
import { useEffect } from 'react';

import { useEntry } from '@/ui/machine';
import { Offline } from '@/ui/offline';
import { MachinePage } from '@/ui/page';
import { useFrame } from '@/ui/use-live';

/** From the line that says that the connection was lost. Goes away when it is back. */
export default function OfflinePage() {
  const router = useRouter();
  const focused = useIsFocused();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const online = frame.status === 'online';
  useEffect(() => {
    // Back to where it was opened, which can be a form that is half filled in.
    if (online && focused) router.back();
  }, [online, focused, router]);
  return (
    <MachinePage title="Offline" state={frame} says={false}>
      <Offline state={frame} />
    </MachinePage>
  );
}
