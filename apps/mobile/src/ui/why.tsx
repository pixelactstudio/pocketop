// What a machine does out of the ordinary: one line below the alert, and a sheet with the programs behind it.
import type { Finding } from '@pocketop/protocol';
import { useState } from 'react';
import { View } from 'react-native';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { Disconnected } from '@pocketop/client/connection.ts';
import { shortly, signOf } from '@pocketop/client/why.ts';

import { AlertLine } from './alerts.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { useNow } from './now.ts';
import { FactRow, ListRow } from './rows.tsx';
import { SheetOverPage } from './sheet.tsx';
import { usePick } from './use-live.ts';

/** Nothing while all is as usual, and nothing from an older agent. */
export function Unusual() {
  const { connection } = useEntry();
  const online = usePick(connection, ({ status }) => status === 'online');
  const knows = usePick(connection, ({ level }) => level >= 5);
  // The machine reads a week of its history for this, so not more often.
  const round = Math.floor(useNow() / 300_000);
  const { data } = useAnswer(knows ? `why ${round}` : null, online, () =>
    connection.why().then(
      (why) => why.unusual,
      (error: Error) => {
        if (error instanceof Disconnected) throw error;
        // Not what was found before: it would stay as the last ten minutes for good.
        return [];
      },
    ),
  );
  const [open, setOpen] = useState(false);
  // As when it was opened, so that nothing changes while it is read.
  const [seen, setSeen] = useState<Finding[]>([]);
  const found = online ? (data ?? []) : [];
  const [first] = found;
  return (
    <>
      {first ? (
        <AlertLine
          severity="info"
          remark
          text={`Last 10 min: ${shortly(cleanText(first.says, 200))}`}
          since={found.length > 1 ? `+${found.length - 1}` : undefined}
          onPress={() => {
            setSeen(found);
            setOpen(true);
          }}
        />
      ) : null}
      <SheetOverPage
        visible={open}
        title="Out of the ordinary"
        sub="The last 10 minutes, against the week before"
        onClose={() => setOpen(false)}
      >
        {seen.map((finding) => (
          <View key={`${finding.metric} ${finding.says}`}>
            <ListRow
              icon={signOf(finding)}
              title={cleanText(finding.says, 200)}
              // The number is at the end, and a long name of a card or a disk would cut it off.
              lines={3}
              second={`Usually it stays below ${clean(finding.usual)}`}
              arrow={false}
            />
            {finding.programs.map((program) => (
              <FactRow
                key={program.name}
                name={clean(program.name)}
                value={clean(program.now)}
                second={`usually ${clean(program.usual)}`}
              />
            ))}
          </View>
        ))}
      </SheetOverPage>
    </>
  );
}
