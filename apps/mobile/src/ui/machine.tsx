import { useIsFocused, useLocalSearchParams } from 'expo-router';
import { createContext, use, useEffect, useState, type PropsWithChildren } from 'react';
import { StyleSheet, ToastAndroid, View } from 'react-native';
import type { Permissions } from '@pocketop/protocol';

import { allowCommand, asAdministrator } from '../lib/admin.ts';
import { Disconnected, type Action, type State } from '../lib/connection.ts';
import { ago } from '../lib/format.ts';
import { readable } from '../lib/rules.ts';
import { useMachines, type Entry } from '../machines.ts';
import { Button, Icon, Notice, styles as shared, Text } from './kit.tsx';
import { useNow } from './now.ts';
import { useColors } from './theme.ts';

const MachineContext = createContext<Entry | null>(null);

/** Finds the machine of this route. The screens inside get it with `useEntry`. */
export function MachineRoute({ children }: PropsWithChildren) {
  const { id } = useLocalSearchParams<{ id: string }>();
  const found = useMachines().find(({ machine }) => machine.fingerprint === id);
  // Keeps the last one while the screen of a removed machine slides away.
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const entry = found ?? last;
  if (!entry) return <Notice icon="computer" title="This machine is not paired" />;
  return <MachineContext value={entry}>{children}</MachineContext>;
}

export function useEntry(): Entry {
  const entry = use(MachineContext);
  if (!entry) throw new Error('outside of MachineRoute');
  return entry;
}

/** Above data that may be old, or in place of data that never came. */
export function ConnectionNote({ state, empty }: { state: State; empty: boolean }) {
  const { machine, connection } = useEntry();
  const colors = useColors();
  const now = useNow();
  const { status, problem } = state;
  if (status === 'online') return empty ? <Notice busy title="Reading the machine…" /> : null;
  if (status !== 'offline' && status !== 'refused') return <Notice busy title="Connecting…" />;

  const title = status === 'refused' ? 'The machine refused this phone' : 'Offline';
  const seen = machine.lastSeen === null ? '' : ` Last seen ${ago(machine.lastSeen, now)}.`;
  const retry = <Button icon="refresh" label="Try again" onPress={() => connection.start()} />;
  if (empty) {
    return (
      <Notice icon="cloud_off" title={title} text={`${problem ?? ''}${seen}`}>
        {retry}
      </Notice>
    );
  }
  return (
    <View style={[styles.banner, { backgroundColor: colors.surface, borderColor: colors.line }]}>
      <View style={shared.row}>
        <Icon name="cloud_off" />
        <Text strong>{title}. This is what it was before.</Text>
      </View>
      <Text size="small" color="muted">
        {`${problem ?? ''}${seen}`}
      </Text>
      {retry}
    </View>
  );
}

const RIGHTS: Record<keyof Permissions, string> = {
  kill: 'end processes',
  services: 'restart services',
  alerts: 'change alerts',
};

/** In place of a button that would not work. */
export function PermitNote({ missing, state }: { missing: keyof Permissions; state: State }) {
  const { machine, connection } = useEntry();
  const { data: status, error } = useAnswer('status', state.status === 'online', () => connection.status());
  if (!status && !error) return null;

  const { where, command } = asAdministrator(
    allowCommand(machine.device, state.permissions, missing),
    status?.system ?? '',
  );
  return (
    <Notice
      icon="lock"
      title={`This phone may not ${RIGHTS[missing]}`}
      text={`Only an administrator can permit it. ${where}`}
    >
      <Text selectable strong style={shared.center}>
        {command}
      </Text>
    </Notice>
  );
}

/** In place of rules and receivers, which an older agent cannot show. */
export function OldNote() {
  const { machine } = useEntry();
  return (
    <Notice
      icon="update"
      title={`Update Pocketop on ${machine.name}`}
      text="The version there is too old to show or change alert rules and receivers in this app. Everything else works as before."
    />
  );
}

/** Does things on the machine for a form, which stays as it is when that fails. */
export function useAct() {
  const { connection } = useEntry();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const act = async (request: Action, done?: string): Promise<boolean> => {
    setBusy(true);
    setProblem(null);
    try {
      await connection.act(request);
      if (done) ToastAndroid.show(done, ToastAndroid.SHORT);
      return true;
    } catch (error) {
      setProblem(readable(error instanceof Error ? error.message : String(error)));
      return false;
    } finally {
      setBusy(false);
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
  const [result, setResult] = useState<{ of: string; data: T | null; error: string | null } | null>(null);
  const wanted = key === null ? null : `${key} ${round}`;
  const missing = wanted !== null && result?.of !== wanted;

  useEffect(() => {
    if (!missing || !online || !focused) return;
    let current = true;
    const finish = (data: T | null, error: string | null) => {
      if (current) setResult((before) => ({ of: wanted, data: data ?? before?.data ?? null, error }));
    };
    ask().then(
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

const styles = StyleSheet.create({
  banner: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 16, gap: 8 },
});
