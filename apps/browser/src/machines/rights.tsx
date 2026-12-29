// What this browser may do on one machine. The machine tells only what both it and this sign-in
// allow, so what the sign-in does not allow cannot be known.
import type { Permissions } from '@pocketop/protocol';

import { useApp } from '../context.ts';
import { Words } from '../parts.tsx';
import { Facts } from '../parts/rows.tsx';
import { RIGHTS } from './said.ts';
import { LINK_COMMAND } from '../words.ts';

export function Rights({ permissions, name }: { permissions: Permissions; name: string | null }) {
  const { fresh, control } = useApp();
  /** `name` is null for this computer, where the sign-in is all that limits. */
  const isHidden = (key: keyof Permissions) => name !== null && !(key === 'logs' ? fresh : control);
  const said = (key: keyof Permissions) =>
    isHidden(key) ? (
      <span className="quiet">Not with this sign-in</span>
    ) : !permissions[key] ? (
      'No'
    ) : // The agent of this computer takes that from an administrator only, never from this page.
    name === null && key === 'settings' ? (
      <span className="quiet">Only an administrator</span>
    ) : (
      'Yes'
    );
  return (
    <>
      <Facts
        rows={[
          ['See what it does', 'Yes'],
          ...RIGHTS.map(({ key, name }) => [name, said(key)] as const),
        ]}
      />
      {name !== null && !control ? (
        <p className="quiet">
          <Words
            text={`This sign-in may not change anything, so what ${name} allows cannot be seen here. Open a link from \`${LINK_COMMAND} --control\` to see and use it.`}
          />
        </p>
      ) : null}
    </>
  );
}
