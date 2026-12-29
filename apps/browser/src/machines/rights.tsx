// What another machine lets this browser do.
import type { Permissions } from '@pocketop/protocol';

import { Facts } from '../parts/rows.tsx';
import { RIGHTS } from './said.ts';

export function Rights({ permissions }: { permissions: Permissions }) {
  return (
    <Facts rows={[['See what it does', 'Yes'], ...RIGHTS.map(({ key, name }) => [name, permissions[key] ? 'Yes' : 'No'] as const)]} />
  );
}
