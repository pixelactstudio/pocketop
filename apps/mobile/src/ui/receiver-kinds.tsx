// The kinds of receivers, to choose one for a new receiver.
import { KINDS, RECEIVERS, type Kind } from '@pocketop/client/receivers.ts';

import { ReceiverRow } from './alerts.tsx';

export function ReceiverKinds({ onChoose }: { onChoose: (kind: Kind) => void }) {
  return KINDS.map((kind) => (
    <ReceiverRow
      key={kind}
      name={kind}
      title={RECEIVERS[kind].label}
      second={RECEIVERS[kind].about}
      onPress={() => onChoose(kind)}
    />
  ));
}
