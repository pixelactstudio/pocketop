// Letting another device in at several machines at once, with one code.
import { clean } from '@pocketop/client/check.ts';
import { plural } from '@pocketop/client/format.ts';
import { NO_RIGHTS, share, type Shared } from '@pocketop/client/devices.ts';
import type { Permissions } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { useEffect, useRef, useState } from 'react';

import { useApp } from '../context.ts';
import { Icon } from '../parts.tsx';
import { Segmented } from '../parts/controls.tsx';
import { SwitchField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { say } from '../parts/toast.tsx';
import { isByAccount } from '../session.ts';
import { Head } from './head.tsx';
import './machines.css';
import { QrCode } from './qr-code.tsx';
import { Unable, whyNot } from './unable.tsx';
import { useStates } from './use-states.ts';

/** A code of a machine works for this long. */
const LASTS_MS = 5 * 60_000;
const NOTHING = {};
const EVERYTHING = Object.fromEntries(Object.keys(NO_RIGHTS).map((right) => [right, true])) as Permissions;

type Way = 'look' | 'same';
const WAYS: Record<Way, string> = { look: 'Only look', same: 'The same as this browser' };

export default function Share() {
  const { machines } = useApp();
  const all = useStates(machines, NOTHING).all.map((one) => ({ ...one, why: whyNot(one) }));
  const can = all.filter((one) => one.why === null);
  const cannot = all.flatMap((one) => (one.why === null ? [] : [{ ...one, why: one.why }]));
  // What was switched off: a machine that answers later is chosen as the others.
  const [off, setOff] = useState<ReadonlySet<string>>(new Set());
  const chosen = can.filter(({ machine }) => !off.has(machine.id));
  const [way, setWay] = useState<Way>('look');
  const [isBusy, setBusy] = useState(false);
  const [made, setMade] = useState<Shared | null>(null);
  const onlyLook = chosen.filter(({ machine, state }) => isByAccount(machine, state.device));

  async function make() {
    if (isBusy || chosen.length === 0) return;
    setBusy(true);
    const places = chosen.map(({ machine, connection, state }) => ({
      id: machine.id,
      name: clean(machine.name),
      connection,
      onlyLook: isByAccount(machine, state.device),
    }));
    setMade(await share(places, way === 'same' ? EVERYTHING : NO_RIGHTS));
    setBusy(false);
  }

  return (
    <div className="machines-wrap">
      <Head title="Show on another device" second="One code lets a phone or another computer in at all machines that you choose." />
      {made?.link ? (
        <Code {...made} link={made.link} onNew={() => setMade(null)} />
      ) : machines.length === 0 ? (
        <div className="sheet machines-one">
          <p>There is no machine here yet.</p>
          <Link to="/add" className="button primary">
            Add a machine
          </Link>
        </div>
      ) : (
        <div className="sheet machines-add">
          <div className="machines-column">
            <Section title="Machines">
              {can.length === 0 ? (
                <p role="status">
                  {all.some(({ state }) => state.status === 'connecting')
                    ? 'Connecting to your machines…'
                    : 'No machine can do this now.'}
                </p>
              ) : (
                <div className="machines-choose">
                  {can.map(({ machine }) => (
                    <SwitchField
                      key={machine.id}
                      label={clean(machine.name)}
                      checked={!off.has(machine.id)}
                      onChange={(on) => {
                        const next = new Set(off);
                        if (on) next.delete(machine.id);
                        else next.add(machine.id);
                        setOff(next);
                      }}
                    />
                  ))}
                </div>
              )}
            </Section>
            <Section title="What may the other device do?">
              <Segmented label="What may the other device do?" options={WAYS} value={way} onChange={setWay} />
              <p>
                {way === 'look'
                  ? 'It sees what your machines do, and changes nothing.'
                  : 'On each machine it may do what this browser may do there.'}
              </p>
              {way === 'same' && onlyLook.length > 0 ? (
                <p>It can only look at {onlyLook.map(({ machine }) => clean(machine.name)).join(', ')}: more cannot be given from here.</p>
              ) : null}
              <div className="actions">
                <button className="button primary" disabled={chosen.length === 0} aria-disabled={isBusy} onClick={() => void make()}>
                  <Icon name="scan" size={18} />
                  {isBusy ? 'Asking the machines…' : 'Show the code'}
                </button>
              </div>
              {made ? <Left left={made.left} title="No machine gave a code" /> : null}
            </Section>
          </div>
          {cannot.length > 0 ? (
            <div className="machines-column">
              <Section title="Not possible now">
                <Unable list={cannot} />
              </Section>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}

function Left({ left, title }: { left: Shared['left']; title: string }) {
  if (left.length === 0) return null;
  return (
    <div className="machines-problem" role="alert">
      <h3>{title}</h3>
      <ul className="machines-unable">
        {left.map(({ name, why }) => (
          <li key={name}>
            <b>{name}</b>: {why}
          </li>
        ))}
      </ul>
    </div>
  );
}

function Code({ link, count, left, onNew }: Shared & { link: string; onNew: () => void }) {
  const [isOld, setOld] = useState(false);
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    title.current!.focus();
    const timer = setTimeout(() => setOld(true), LASTS_MS);
    return () => clearTimeout(timer);
  }, [link]);

  const copy = () =>
    navigator.clipboard.writeText(link).then(
      () => say('Copied'),
      () => say('This browser did not copy it.'),
    );

  return (
    <div className="sheet machines-code">
      {isOld ? null : <QrCode text={link} label={`QR code that lets a device in at ${plural(count, 'machine')}`} />}
      <div className="machines-code-words">
        <h2 ref={title} tabIndex={-1}>
          {isOld ? 'This code is too old' : `For ${plural(count, 'machine')}`}
        </h2>
        {isOld ? (
          <p role="status">It worked for five minutes. Make a new one.</p>
        ) : (
          <>
            <p>
              <b>Works once, for five minutes.</b>
            </p>
            <p>Scan it with Pocketop on your phone. On a computer, copy the link and paste it under “Add a machine”.</p>
            <p>Whoever has the code gets in, so show it only to your own device.</p>
          </>
        )}
        <div className="actions">
          {isOld ? null : (
            <button className="button primary" onClick={() => void copy()}>
              <Icon name="copy" size={18} />
              Copy the link
            </button>
          )}
          <button className={isOld ? 'button primary' : 'button'} onClick={onNew}>
            {isOld ? 'Make a new code' : 'Change'}
          </button>
        </div>
        <Left left={left} title="Not in this code" />
      </div>
    </div>
  );
}
