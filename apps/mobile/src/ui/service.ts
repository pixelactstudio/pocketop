import type { ServiceState } from '@pocketop/protocol';

/** Never only a color: there is always an icon and a word. */
export function serviceLook(state: ServiceState) {
  switch (state) {
    case 'running':
      return { icon: 'check_circle', color: 'good', text: 'Running' } as const;
    case 'failed':
      return { icon: 'error', color: 'critical', text: 'Failed' } as const;
    case 'changing':
      return { icon: 'sync', color: 'muted', text: 'Changing' } as const;
    default:
      return { icon: 'cancel', color: 'muted', text: 'Stopped' } as const;
  }
}
