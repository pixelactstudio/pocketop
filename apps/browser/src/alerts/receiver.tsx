// One receiver: test, replace or remove it, and the rules that send to it.
import { rulesTo } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { kindLabel, knownKind, RECEIVERS } from '@pocketop/client/receivers.ts';
import { capital } from '@pocketop/client/said.ts';
import type { ReceiverInfo } from '@pocketop/protocol';
import { useNavigate, useParams } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { DetailHead } from '../parts/detail.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { Section } from '../parts/page.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Command, Failed, NotAllowed, Nothing, TooOld, useMay, Waiting } from '../parts/states.tsx';
import { useAsk } from '../use.ts';
import { said, useRules } from './data.ts';
import { ReceiverForm } from './receiver-form.tsx';
import './alerts.css';

function One({ receiver, isOnly }: { receiver: ReceiverInfo; isOnly: boolean }) {
  const { machine, connection, online } = useScreen();
  const may = useMay('alerts');
  const navigate = useNavigate();
  const rules = useRules().data;
  const { name, kind, inFile, problem } = receiver;
  const [test, setTest] = useState<{ busy?: true; sent?: true; why?: string }>({});
  const [isReplacing, setReplacing] = useState(false);
  const known = knownKind(kind);
  const takes = rules ? rulesTo(rules, name) : undefined;

  const send = async () => {
    if (test.busy) return;
    setTest({ busy: true });
    try {
      await connection.act({ type: 'testReceiver', name });
      setTest({ sent: true });
    } catch (error) {
      setTest({ why: said(error) });
    }
  };
  const remove = () =>
    askFirst({
      title: `Remove ${clean(name)}?`,
      text: `On ${clean(machine.name)}. ${
        isOnly
          ? 'It is the only receiver, so nobody gets a message any more.'
          : 'Rules that only went there go where the config file says.'
      }`,
      action: 'Remove',
      working: 'Removing…',
      danger: true,
      done: `${clean(name)} was removed`,
      run: async () => {
        await connection.act({ type: 'removeReceiver', name });
        await navigate({ to: '/machines/$id/alerts/receivers', params: { id: machine.id }, replace: true });
      },
    });

  return (
    <>
      {problem === null ? null : <p className="alerts-problem">Does not work: {cleanText(problem, 300)}</p>}
      {may ? (
        <div className="alerts-test">
          <div className="actions">
            <button className="button" disabled={!online} aria-disabled={test.busy} onClick={() => void send()}>
              {test.busy ? 'Sending the test…' : 'Send a test message'}
            </button>
            {!inFile && known && !isReplacing ? (
              <button className="button" disabled={!online} onClick={() => setReplacing(true)}>
                {RECEIVERS[known].replace}
              </button>
            ) : null}
            {inFile ? null : (
              <button className="button danger" disabled={!online} onClick={remove}>
                Remove receiver
              </button>
            )}
          </div>
          <p role="status" className={test.why ? 'alerts-problem' : 'quiet'}>
            {test.sent
              ? 'The test message was sent. Look whether it has arrived.'
              : test.why
                ? `The test message was not sent: ${test.why}`
                : ''}
          </p>
        </div>
      ) : null}
      {inFile ? (
        <div className="note">
          <p>This receiver is in the config file and can only be changed there. This shows where the file is:</p>
          <Command text="pocketop config path" />
        </div>
      ) : !may ? (
        <NotAllowed right="alerts" />
      ) : isReplacing && known ? (
        <Section title={RECEIVERS[known].replace}>
          <ReceiverForm receiver={receiver} onDone={() => setReplacing(false)} />
        </Section>
      ) : null}
      {takes ? (
        <Section title="Rules that send to it">
          {takes.length ? (
            <ul className="items">
              {takes.map((rule) => (
                <li key={rule}>
                  <LinkItem
                    to="/machines/$id/alerts/rules/$name"
                    params={{ id: machine.id, name: rule }}
                    name={capital(rule)}
                    value={<Icon name="next" size={16} />}
                  />
                </li>
              ))}
            </ul>
          ) : (
            <Nothing>No rule that is on sends to it.</Nothing>
          )}
        </Section>
      ) : null}
    </>
  );
}

function Found({ name }: { name: string }) {
  const { connection, state, online } = useScreen();
  // Under a name of its own, so that what the list knew before it was added does not count.
  const receivers = useAsk(`receiver ${name}`, () => connection.receivers(), { version: state.edits, every: 15_000 });
  const found = receivers.data?.find((one) => one.name === name);
  // What was typed must not go away with the receiver.
  const [last, setLast] = useState(found);
  if (found && JSON.stringify(found) !== JSON.stringify(last)) setLast(found);
  const receiver = last;
  const isOld = state.tooOldFor.includes('rules');
  return (
    <>
      <DetailHead
        title={clean(name)}
        second={receiver ? [kindLabel(receiver.kind), receiver.inFile && 'in the config file'].filter(Boolean).join(', ') : undefined}
        mark={receiver ? <ProgramMark name={receiver.kind} inside={null} /> : undefined}
      />
      {isOld ? (
        <TooOld says="Receivers can be seen and changed here with a newer version." />
      ) : receiver ? (
        <>
          {receivers.data && !found ? (
            <p className="alerts-problem" role="alert">
              Somebody removed this receiver meanwhile.
            </p>
          ) : null}
          <One receiver={receiver} isOnly={(receivers.data?.length ?? 0) < 2} />
        </>
      ) : receivers.failed ? (
        <Failed text={said(receivers.failed)} onRetry={receivers.reload} />
      ) : receivers.data ? (
        <Nothing>There is no receiver with this name.</Nothing>
      ) : online ? (
        <Waiting />
      ) : (
        <Nothing>Shows when the machine is back.</Nothing>
      )}
    </>
  );
}

export default function Receiver() {
  const { name } = useParams({ strict: false });
  return <Found key={name} name={name!} />;
}
