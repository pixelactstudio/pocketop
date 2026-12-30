// The devices that get into your machines, and taking one out of all of them.
import { clean } from '@pocketop/client/check.ts';
import { type Everywhere, everywhere, removeEverywhere } from '@pocketop/client/devices.ts';
import { plural, when } from '@pocketop/client/format.ts';
import { useEffect, useState } from 'react';

import { useApp } from '../context.ts';
import { Head } from '../machines/head.tsx';
import '../machines/machines.css';
import { Unable, whyNot } from '../machines/unable.tsx';
import { useStates } from '../machines/use-states.ts';
import { askFirst } from '../parts/dialog.tsx';
import { Section } from '../parts/page.tsx';
import { Item } from '../parts/rows.tsx';
import { Waiting } from '../parts/states.tsx';
import { isByAccount } from '../session.ts';
import { useAnswer, useNow } from '../use.ts';

const NOTHING = {};
type Left = { name: string; from: string; left: { name: string; why: string }[] };

const names = (device: Everywhere) => device.places.map(({ place }) => place.name).join(', ');

export default function Devices() {
  const { machines, computer } = useApp();
  // This computer is asked too when it is hidden: a device may get in there.
  const own = machines.some(({ id }) => id === 'this') ? machines : [{ id: 'this', name: computer || 'This computer' }, ...machines];
  const all = useStates(own, NOTHING).all.map((one) => ({ ...one, why: whyNot(one) }));
  const askable = all.filter((one) => one.why === null);
  const ids = askable.map(({ machine }) => machine.id).join();
  const now = useNow(60_000);
  const [outcome, setOutcome] = useState<Left | null>(null);

  const asked = useAnswer(
    'devices',
    askable.length > 0,
    () =>
      Promise.all(
        askable.map(async ({ machine, connection, state }) => {
          const place = { id: machine.id, name: clean(machine.name), connection, onlyLook: isByAccount(machine, state.device) };
          try {
            return { place, devices: await connection.devices(), failed: null };
          } catch (error) {
            return { place, devices: [], failed: error instanceof Error ? error.message : String(error) };
          }
        }),
      ),
    60_000,
  );
  // Again when another machine answers, and what is shown stays meanwhile.
  useEffect(asked.reload, [ids]);

  const lists = asked.data ?? [];
  const devices = everywhere(lists);
  const failed = lists.flatMap(({ place, failed }) => (failed ? [{ name: place.name, why: failed }] : []));
  const cannot = all.flatMap((one) => (one.why === null ? [] : [{ ...one, why: one.why }]));
  const isLooking = !asked.data && (askable.length > 0 || all.some(({ state }) => state.status === 'connecting'));

  const remove = (device: Everywhere) => {
    const stays = device.places.filter((one) => one.stays);
    askFirst({
      title: `Remove ${device.name}?`,
      text: (
        <>
          It loses its access to {names(device)}.
          {stays.map(({ place, stays }) => (
            <span key={place.id}>
              {' '}
              Not on {place.name}: {stays}
            </span>
          ))}
          {device.own ? ' This is the browser that you use now: it cannot open those machines afterwards.' : ''}
        </>
      ),
      action: 'Remove',
      working: 'Removing…',
      danger: true,
      run: async () => {
        const left = await removeEverywhere(device);
        const from = device.places.map(({ place }) => place.name).filter((name) => !left.some((one) => one.name === name));
        setOutcome({ name: device.name, from: from.join(', '), left });
        asked.reload();
      },
    });
  };

  return (
    <div className="machines-wrap">
      <Head
        title="Devices"
        second="Phones, computers and browsers that get into your machines."
        back={{ to: '/settings' }}
        backWords="Settings"
      />
      <div className="sheet machines-add">
        <div className="machines-column">
          <div role="status">
            {outcome ? (
              <div className="machines-problem">
                <h3>
                  {outcome.from ? `${outcome.name} was removed from ${outcome.from}` : `${outcome.name} was not removed`}
                </h3>
                {outcome.left.map(({ name, why }) => (
                  <p key={name}>
                    <b>Still gets into {name}:</b> {why}
                  </p>
                ))}
              </div>
            ) : null}
          </div>
          <Section title={devices.length ? plural(devices.length, 'device') : 'Devices'}>
            {isLooking ? (
              <Waiting rows={3} />
            ) : devices.length === 0 ? (
              <p>{askable.length ? 'No other device gets into the machines that were asked.' : 'No machine could be asked.'}</p>
            ) : (
              <ul className="items">
                {devices.map((device) => (
                  <li key={device.name}>
                    <Item
                      icon={device.person ? 'user' : 'device'}
                      name={
                        <>
                          {device.name}
                          {device.own ? <span className="machines-tag">This browser</span> : null}
                        </>
                      }
                      second={[
                        `On ${names(device)}`,
                        device.online ? 'connected now' : device.lastSeen ? `last seen ${when(device.lastSeen, now)}` : 'never connected',
                        device.person && `device of ${device.person}`,
                      ]
                        .filter(Boolean)
                        .join(' · ')}
                      value={
                        device.places.every((one) => one.stays) ? undefined : (
                          <button className="button" aria-label={`Remove ${device.name}`} onClick={() => remove(device)}>
                            Remove
                          </button>
                        )
                      }
                    />
                    {device.places.every((one) => one.stays) ? <p className="machines-stays">{device.places[0]!.stays}</p> : null}
                  </li>
                ))}
              </ul>
            )}
          </Section>
        </div>
        {cannot.length + failed.length > 0 ? (
          <div className="machines-column">
            <Section title="Not asked">
              <p>A device may still get into these.</p>
              <Unable list={cannot} />
              {failed.length > 0 ? (
                <ul className="machines-unable">
                  {failed.map(({ name, why }) => (
                    <li key={name}>
                      <b>{name}</b>: {why}
                    </li>
                  ))}
                </ul>
              ) : null}
            </Section>
          </div>
        ) : null}
      </div>
    </div>
  );
}
