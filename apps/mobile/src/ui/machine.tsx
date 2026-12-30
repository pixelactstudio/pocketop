import { useIsFocused, useLocalSearchParams, useRouter } from 'expo-router';
import { createContext, use, useEffect, useState, type PropsWithChildren } from 'react';
import { ToastAndroid, View } from 'react-native';
import { Disconnected, type Action } from '@pocketop/client/connection.ts';
import { readable } from '@pocketop/client/rules.ts';

import phone from '../../modules/pocketop-phone/index.ts';
import { useMachines, type Entry } from '../machines.ts';
import { TopBar } from './bars.tsx';
import { counted, useRound } from './pull.tsx';
import { useTheme } from './theme.ts';
import { useWatch } from './use-live.ts';

const MachineContext = createContext<Entry | null>(null);

/** Finds the machine of this route. The screens inside get it with `useEntry`. */
export function MachineRoute({ children }: PropsWithChildren) {
  const { id } = useLocalSearchParams<{ id: string }>();
  const found = useMachines().find(({ machine }) => machine.fingerprint === id);
  // Keeps the last one while the screen of a removed machine slides away.
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const entry = found ?? last;
  if (!entry) return <NotPaired />;
  return (
    <MachineContext value={entry}>
      <Watches key={entry.machine.fingerprint} />
      {children}
    </MachineContext>
  );
}

const MEASURES = { cpu: true, memory: true, disks: true, networks: true, busiest: true };

/** What the graphs of the main pages show, on every page of a machine: they have no gap after coming back. */
function Watches() {
  useWatch(useEntry().connection, MEASURES);
  return null;
}

/** For a link to a machine that was removed. */
function NotPaired() {
  const router = useRouter();
  const theme = useTheme();
  return (
    <View style={{ flex: 1, backgroundColor: theme.stage }}>
      <TopBar title="This machine is not paired" onBack={() => router.dismissTo('/')} />
    </View>
  );
}

/** For what stands outside of the pages of a machine, such as the menu of a row. */
export function OfMachine({ entry, children }: PropsWithChildren<{ entry: Entry }>) {
  return <MachineContext value={entry}>{children}</MachineContext>;
}

export function useEntry(): Entry {
  const entry = use(MachineContext);
  if (!entry) throw new Error('outside of MachineRoute');
  return entry;
}

/** What holding "Live" does on every page of a machine: the night watch. */
export function useNightWatch(): () => void {
  const { machine } = useEntry();
  const router = useRouter();
  return () => {
    phone.tick().catch(console.warn);
    router.push({ pathname: '/machine/[id]/night', params: { id: machine.fingerprint } });
  };
}

/** Does things on the machine for a form, which stays as it is when that fails. */
export function useAct() {
  const { connection } = useEntry();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  /** `leave` goes away from the page. Until it is gone, nothing on it can be done a second time. */
  const act = async (request: Action, done?: string, leave?: () => void): Promise<boolean> => {
    setBusy(true);
    setProblem(null);
    try {
      await connection.act(request);
      phone.tick().catch(console.warn);
      if (done) ToastAndroid.show(done, ToastAndroid.SHORT);
      if (leave) leave();
      else setBusy(false);
      return true;
    } catch (error) {
      setProblem(readable(error instanceof Error ? error.message : String(error)));
      setBusy(false);
      return false;
    }
  };
  return { busy, problem, setProblem, act };
}

export type Answer<T> = { data: T | null; error: string | null; loading: boolean; reload: () => void };

/**
 * Asks the machine something once the screen is visible and the machine is there, and again when
 * `key` changes. The answer before stays until the next one is here. No key asks nothing.
 */
export function useAnswer<T>(key: string | null, online: boolean, ask: () => Promise<T>): Answer<T> {
  const focused = useIsFocused();
  const [round, setRound] = useState(0);
  const pulls = useRound();
  const [result, setResult] = useState<{ of: string; data: T | null; error: string | null } | null>(null);
  const wanted = key === null ? null : `${key} ${round} ${pulls}`;
  const missing = wanted !== null && result?.of !== wanted;

  useEffect(() => {
    if (!missing || !online || !focused) return;
    let current = true;
    const finish = (data: T | null, error: string | null) => {
      if (current) setResult((before) => ({ of: wanted, data: data ?? before?.data ?? null, error }));
    };
    counted(ask()).then(
      (data) => finish(data, null),
      (error: Error) => {
        // Stays missing then, so it is asked for again after the connection is back.
        if (!(error instanceof Disconnected)) finish(null, error.message);
      },
    );
    return () => {
      current = false;
    };
    // `ask` is a new function on each render. What it asks for is in the key.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [missing, online, focused, wanted]);

  return {
    data: key === null ? null : (result?.data ?? null),
    error: missing ? null : (result?.error ?? null),
    loading: missing && online,
    reload: () => setRound(round + 1),
  };
}
