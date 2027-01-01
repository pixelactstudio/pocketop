// The one line of the first screen about updates: that there is one, how far it is and what became of it.
import { useRouter } from 'expo-router';

import { newsPage } from '../lib/news.ts';
import { useUpdateLine } from '../update.ts';
import { StatusLine } from './status-line.tsx';

export function UpdateLine() {
  const router = useRouter();
  const line = useUpdateLine();
  if (!line) return null;
  const { text, action, isUpdated, close } = line;
  const open = () => {
    if (isUpdated) close?.();
    router.push(isUpdated ? newsPage() : '/settings/update');
  };
  return <StatusLine color="accent" text={text} action={action} onPress={open} onClose={close} near />;
}
