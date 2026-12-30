// What SSH asks before it lets the page in, and what it said when it did not.
import { UPDATE } from '@pocketop/client/admin.ts';
import type { Question as Asked } from '@pocketop/client/connection.ts';
import { type FormEvent, useId, useRef } from 'react';

import { Words } from '../parts.tsx';
import { Command } from '../parts/states.tsx';
import type { Trouble } from '../words.ts';
import './machines.css';
import { copyIdCommand } from './said.ts';

const KINDS = {
  password: { title: 'SSH asks for a password', yes: 'Sign in', no: 'Cancel' },
  text: { title: 'SSH asks', yes: 'Continue', no: 'Cancel' },
  confirm: { title: 'Do you trust this machine?', yes: 'Yes, trust it', no: 'No' },
} as const;

/**
 * The answer goes from the field to the connection and is kept nowhere else: the field has no state,
 * and is gone with the question.
 */
export function Question({ ask, destination }: { ask: Asked; destination?: string }) {
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  const { title, yes, no } = KINDS[ask.kind];
  const isConfirm = ask.kind === 'confirm';

  function send(event: FormEvent) {
    event.preventDefault();
    ask.answer(isConfirm ? 'yes' : field.current!.value);
  }

  return (
    <form className="form machines-question" autoComplete="off" onSubmit={send} aria-labelledby={`${id}-title`}>
      <h3 id={`${id}-title`}>{title}</h3>
      {isConfirm ? (
        <p id={`${id}-prompt`} className="machines-prompt">
          {ask.prompt}
        </p>
      ) : (
        <div className="form-field">
          <label htmlFor={id}>{ask.prompt}</label>
          <input
            ref={field}
            id={id}
            className="input"
            type={ask.kind === 'password' ? 'password' : 'text'}
            autoFocus
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
          />
        </div>
      )}
      <div className="actions">
        <button className="button primary">{yes}</button>
        {/* Enter alone must not trust a machine. */}
        <button type="button" className="button" autoFocus={isConfirm} aria-describedby={isConfirm ? `${id}-prompt` : undefined} onClick={() => ask.answer(null)}>
          {no}
        </button>
      </div>
      {ask.kind === 'password' ? (
        <>
          {destination ? (
            <>
              <p>With a key, no password is needed. This sets one up:</p>
              <Command text={copyIdCommand(destination)} />
            </>
          ) : null}
          <p>
            <Words text="The password stays in the memory of `pocketop web` until it ends, and is not saved." />
          </p>
        </>
      ) : null}
    </form>
  );
}

/** Below the words of a trouble with SSH: what it said, and the command that puts it right. */
export function SshSaid({ trouble, detail, destination }: { trouble: Trouble; detail: string | null; destination?: string }) {
  return (
    <>
      {detail ? (
        <p className="machines-said">
          SSH said: <code>{detail}</code>
        </p>
      ) : null}
      {trouble === 'sshMissing' ? <Command text={UPDATE.unix} /> : null}
      {trouble === 'sshLogin' && destination ? (
        <>
          <p>With a key, no password is needed. This sets one up:</p>
          <Command text={copyIdCommand(destination)} />
        </>
      ) : null}
    </>
  );
}
