// A new alert rule, empty or as a page that offers "Alert me" filled it in.
import { filledIn } from '@pocketop/client/alert-me.ts';
import { useSearch } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { DetailHead } from '../parts/detail.tsx';
import { NotAllowed, TooOld, useMay } from '../parts/states.tsx';
import { RuleEditor } from './rule-form.tsx';
import './alerts.css';

export default function NewRule() {
  const { state } = useScreen();
  const may = useMay('alerts');
  const search = useSearch({ strict: false }) as Record<string, string | undefined>;
  const filled = filledIn(search);
  const isOld = state.tooOldFor.includes('rules');
  if (isOld || !may) {
    return (
      <>
        <DetailHead title="New rule" />
        {isOld ? <TooOld says="Alert rules can be made here with a newer version." /> : <NotAllowed right="alerts" />}
      </>
    );
  }
  return <RuleEditor key={JSON.stringify(search)} rule={null} filled={filled} />;
}
