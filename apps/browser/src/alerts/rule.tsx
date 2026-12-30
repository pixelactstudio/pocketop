// One alert rule beside the list, or as a page.
import { clean } from '@pocketop/client/check.ts';
import { capital } from '@pocketop/client/said.ts';
import { useParams } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { DetailHead } from '../parts/detail.tsx';
import { Failed, Nothing, TooOld, useMay, Waiting } from '../parts/states.tsx';
import { useAsk } from '../use.ts';
import { said } from './data.ts';
import { ReadOnly, RuleEditor } from './rule-form.tsx';
import './alerts.css';

export default function Rule() {
  const { name } = useParams({ strict: false });
  return <Found key={name} name={name!} />;
}

function Found({ name }: { name: string }) {
  const { connection, state, online } = useScreen();
  const may = useMay('alerts');
  // Under a name of its own, so that what the list knew before a new name does not count.
  const rules = useAsk(`rule ${name}`, () => connection.rules(), { version: state.edits, every: 15_000 });
  const found = rules.data?.find(({ settings }) => settings.name === name);
  // What was typed must not go away with the rule or the right.
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const [mayEver, setMayEver] = useState(may);
  if (may && !mayEver) setMayEver(true);
  const rule = found ?? last;
  const head = <DetailHead title={capital(clean(name))} />;

  if (state.tooOldFor.includes('rules')) {
    return (
      <>
        {head}
        <TooOld says="Alert rules can be seen and changed here with a newer version." />
      </>
    );
  }
  if (!rule) {
    return (
      <>
        {head}
        {rules.failed ? (
          <Failed text={said(rules.failed)} onRetry={rules.reload} />
        ) : rules.data ? (
          <Nothing>There is no rule with this name.</Nothing>
        ) : online ? (
          <Waiting />
        ) : (
          <Nothing>Shows when the machine is back.</Nothing>
        )}
      </>
    );
  }
  if (rule.source === 'file' || !mayEver) return <ReadOnly rule={rule} />;
  return <RuleEditor rule={rule} isRemoved={!found && !!rules.data} />;
}
