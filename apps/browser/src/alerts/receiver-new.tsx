// A new receiver: its kind, its name and what the kind needs.
import { useScreen } from '../context.ts';
import { DetailHead } from '../parts/detail.tsx';
import { NotAllowed, TooOld, useMay } from '../parts/states.tsx';
import { ReceiverForm } from './receiver-form.tsx';
import './alerts.css';

export default function NewReceiver() {
  const { state } = useScreen();
  const may = useMay('alerts');
  return (
    <>
      <DetailHead title="New receiver" />
      {state.tooOldFor.includes('rules') ? (
        <TooOld says="Receivers can be added here with a newer version." />
      ) : may ? (
        <ReceiverForm receiver={null} />
      ) : (
        <NotAllowed right="alerts" />
      )}
    </>
  );
}
