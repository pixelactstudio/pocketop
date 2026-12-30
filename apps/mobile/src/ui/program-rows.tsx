// The programs that use the most of something, as rows that open them.
import { useRouter } from 'expo-router';
import { use } from 'react';
import { Keyboard } from 'react-native';
import type { Program } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { cores, size } from '@pocketop/client/format.ts';

import { Choosing } from './choosing.ts';
import { useEntry } from './machine.tsx';
import { ProcessRow } from './rows.tsx';

/** The pages that can stand beside the list that opens them. */
const BESIDE = new Set(['process', 'family', 'service', 'container', 'alert', 'repeated', 'rule']);

/**
 * Opens a page of this machine, such as `cpu` or `running`. The id comes from the machine: a tab
 * that was reached over the tab bar has no parameters of its own.
 */
export function useOpenPage() {
  const router = useRouter();
  const id = useEntry().machine.fingerprint;
  const choosing = use(Choosing);
  return (page: string, params?: Record<string, string>) => {
    // A result of a search is tapped while the keyboard is up, which would stay over the next page.
    Keyboard.dismiss();
    if (choosing && params && BESIDE.has(page)) return choosing.choose({ page, params });
    router.push({ pathname: `/machine/[id]/${page}`, params: { id, ...params } });
  };
}

/** Opens the tab Running, which lies below the other pages. */
export function useOpenRunning() {
  const router = useRouter();
  const id = useEntry().machine.fingerprint;
  return () => router.dismissTo({ pathname: '/machine/[id]/running', params: { id } });
}

/** Opens the page of a program, or of the container or service that it stands for. */
export function useOpenProgram() {
  const open = useOpenPage();
  return (name: string, what: 'app' | 'container' | 'service' = 'app') => open(what, { name });
}

/** The container, else the service, else the user of a program. */
export const ofWhom = ({ container, service, user }: Program): string => clean(container ?? service ?? user);

/** By CPU: their cores, and their memory below. */
export function ProgramRows({ programs, old = false }: { programs: Program[]; old?: boolean }) {
  const open = useOpenProgram();
  return programs.map((program) => {
    const { name, user, service, container } = program;
    return (
      <ProcessRow
        key={JSON.stringify([name, user, service, container])}
        name={name}
        inside={container ?? service}
        title={clean(name)}
        second={ofWhom(program)}
        value={cores(program.cpu)}
        other={size(program.memory)}
        state={old ? 'old' : undefined}
        onPress={() => open(name)}
      />
    );
  });
}
