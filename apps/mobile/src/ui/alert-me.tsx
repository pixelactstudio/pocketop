// "Alert me about this", on the page of a disk, a program or a service.
import { useState } from 'react';
import { partsOf, ruleFor, type Wish } from '@pocketop/client/alert-me.ts';
import { clean } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';

import { useAnswer, useEntry } from './machine.tsx';
import { useOpenPage } from './program-rows.tsx';
import { ListRow } from './rows.tsx';
import { SheetOverPage } from './sheet.tsx';

export function AlertMe({ about, second, state, wishes }: {
  /** What the page is about, for the title of the sheet. */
  about: string;
  second: string;
  state: State;
  /** Asked for again with the tap, so that the limits fit what it uses then. */
  wishes: () => Wish[];
}) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const [choices, setChoices] = useState<Wish[]>([]);
  const [shown, setShown] = useState(false);
  const old = state.tooOldFor.includes('rules');
  const { data: rules, error, reload } = useAnswer(old ? null : `rules ${state.edits}`, state.status === 'online', () => connection.rules());
  if (old) return null;

  const make = ({ simple }: Wish) => {
    setShown(false);
    const there = ruleFor(rules ?? [], simple);
    open('rule', there ? { name: there.settings.name } : partsOf(simple));
  };
  const nameOf = ({ simple }: Wish) => {
    const there = ruleFor(rules ?? [], simple);
    return there ? `There is a rule: ${clean(there.settings.name)}` : undefined;
  };
  // Which rule it opens is said before the tap where only one is possible.
  const first = wishes();
  const missing = error ? 'The rules did not load. Tap to try again.' : state.status === 'online' ? second : 'Not while the machine is offline';
  return (
    <>
      <ListRow
        icon="bell"
        title="Alert me about this"
        second={rules ? (first.length === 1 && nameOf(first[0]!)) || second : missing}
        // Without the rules, a second one about the same could come out.
        onPress={
          rules
            ? () => {
                const found = wishes();
                if (found.length === 1) return make(found[0]!);
                setChoices(found);
                setShown(true);
              }
            : error
              ? reload
              : undefined
        }
      />
      <SheetOverPage visible={shown} title={`Alert me about ${about}`} onClose={() => setShown(false)}>
        {choices.map((wish) => (
          <ListRow
            key={wish.title}
            icon={wish.icon}
            title={wish.title}
            second={nameOf(wish) ?? wish.second}
            onPress={() => make(wish)}
          />
        ))}
      </SheetOverPage>
    </>
  );
}
