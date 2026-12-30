// Which machines can be asked to let devices in or to name them, and why the others cannot.
import { allowCommand, asAdministrator, deviceWord } from '@pocketop/client/admin.ts';
import { clean } from '@pocketop/client/check.ts';
import type { Connection, State } from '@pocketop/client/connection.ts';
import { Link } from '@tanstack/react-router';

import { useApp } from '../context.ts';
import { Command } from '../parts/states.tsx';
import { isByAccount, isByPerson, type Machine } from '../session.ts';
import { useStatus } from '../use.ts';
import { TROUBLE, troubleOf } from '../words.ts';

export type Asked = { machine: Machine; connection: Connection; state: State };

/** Why a machine takes no part now, or null when it does. */
export function whyNot({ machine, state }: Asked): string | null {
  // Not `troubleOf` alone: without a graph on the page, a live machine may send no update.
  if (state.status !== 'online' || state.ask) return TROUBLE[troubleOf(state) ?? 'connecting'].short;
  if (!state.agent) return 'The agent does not run there';
  if (state.level < 9) return 'Its Pocketop is too old. Update it there first';
  if (state.permissions.invite) return null;
  if (isByPerson(machine, state.device)) return 'It let this computer in without pairing. Pair it to do this';
  return isByAccount(machine, state.device)
    ? 'The account that SSH uses there may not do this'
    : 'This browser may not do this there';
}

/** The command that allows it, where a command can. */
function Allow({ machine, connection, state }: Asked) {
  const { computer } = useApp();
  const status = useStatus(connection, true);
  const who = deviceWord(state.device, `${clean(computer).slice(0, 55)}, browser`);
  const { where, command } = asAdministrator(allowCommand(who, state.permissions, 'invite'), status?.system ?? '');
  return (
    <>
      <p>{where.replace('the machine', clean(machine.name))}</p>
      <Command text={command} />
    </>
  );
}

export function Unable({ list }: { list: (Asked & { why: string })[] }) {
  return (
    <ul className="machines-unable">
      {list.map((one) => {
        const { machine, state, why } = one;
        const name = clean(machine.name);
        const canAllow = state.status === 'online' && !state.ask && state.agent && state.level >= 9 && !isByAccount(machine, state.device) && !isByPerson(machine, state.device);
        return (
          <li key={machine.id}>
            <p>
              <b>{name}</b>: {why}.{' '}
              {state.ask ? (
                <Link to="/machines/$id" params={{ id: machine.id }} className="machines-link">
                  Answer
                </Link>
              ) : null}
            </p>
            {canAllow ? <Allow {...one} /> : null}
          </li>
        );
      })}
    </ul>
  );
}
