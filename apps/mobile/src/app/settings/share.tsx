// Show on another device: one link that lets a computer or another phone into the machines.
import { useEffect, useState } from 'react';
import { Share, StyleSheet, View } from 'react-native';
import { share, NO_RIGHTS, type Shared } from '@pocketop/client/devices.ts';
import { plural } from '@pocketop/client/format.ts';
import type { Permissions } from '@pocketop/protocol';

import { copy } from '@/copy';
import { useMachines, type Entry } from '@/machines';
import { OptionRow, Result } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { useGoBack, useParams } from '@/ui/choosing';
import { useListed } from '@/ui/glance';
import { Page, useSay } from '@/ui/page';
import { QrCode } from '@/ui/qr-code';
import { Unreached, useReach } from '@/ui/reach';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

/** As long as a code works. */
const WORKS_MS = 5 * 60_000;
/** Each machine gives no more than this phone has there. */
const ALL_RIGHTS: Permissions = { kill: true, services: true, alerts: true, logs: true, settings: true, invite: true };

export default function ShareMachines() {
  const back = useGoBack();
  // With an id, only that machine.
  const { id } = useParams<{ id: string }>();
  const listed = useListed(useMachines()).map(({ entry }) => entry);
  return (
    <Page top={<TopBar title="Show on another device" onBack={back} />}>
      <Sheet>
        <Choose entries={id ? listed.filter(({ machine }) => machine.fingerprint === id) : listed} />
      </Sheet>
    </Page>
  );
}

function Choose({ entries }: { entries: Entry[] }) {
  const reach = useReach(entries);
  const [skipped, setSkipped] = useState<string[]>([]);
  const [same, setSame] = useState(false);
  const [busy, setBusy] = useState(false);
  const [made, setMade] = useState<(Shared & { until: number }) | null>(null);
  const chosen = reach.filter(({ entry, why }) => !why && !skipped.includes(entry.machine.fingerprint));

  if (made) return <Made {...made} onAgain={() => setMade(null)} />;

  const make = async () => {
    setBusy(true);
    const until = Date.now() + WORKS_MS;
    const places = chosen.map(({ entry: { machine, connection } }) => ({
      id: machine.fingerprint,
      name: machine.name,
      connection,
    }));
    setMade({ ...(await share(places, same ? ALL_RIGHTS : NO_RIGHTS)), until });
    setBusy(false);
  };

  return (
    <>
      <View>
        <SectionTitle title={entries.length > 1 ? 'Machines' : 'Machine'} />
        {reach.map(({ entry, why }) => {
          const id = entry.machine.fingerprint;
          return why ? (
            <Unreached key={id} entry={entry} why={why} alone={entries.length === 1} />
          ) : (
            <ListRow
              key={id}
              icon="machine"
              title={entry.machine.name}
              toggle={{
                on: !skipped.includes(id),
                onChange: (on) => setSkipped(on ? skipped.filter((one) => one !== id) : [...skipped, id]),
              }}
            />
          );
        })}
      </View>
      <View>
        <SectionTitle title="What it may do" />
        <OptionRow title="Only look" chosen={!same} onPress={() => setSame(false)} />
        <OptionRow title="The same as this phone" chosen={same} onPress={() => setSame(true)} />
      </View>
      <View style={styles.inset}>
        <Button label="Make the link" working={busy} off={chosen.length === 0} onPress={make} />
        <Text kind="paragraph" color="textQuiet">
          The link works once, for five minutes.
        </Text>
      </View>
    </>
  );
}

/** The milliseconds until then, new each second. */
function useLeft(until: number): number {
  const [now, setNow] = useState(Date.now);
  const over = now >= until;
  useEffect(() => {
    if (over) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [over]);
  return Math.max(0, until - now);
}

/** `4:32` */
function minutes(ms: number): string {
  const seconds = Math.ceil(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

function Made({ link, count, left, until, onAgain }: Shared & { until: number; onAgain: () => void }) {
  const say = useSay();
  const time = useLeft(until);
  const over = time === 0;
  return (
    <>
      {link && !over ? (
        <View>
          <SectionTitle title={`Link for ${plural(count, 'machine')}`} />
          <View style={styles.inset}>
            <Text kind="paragraph">
              Paste the link in “pocketop web” on the computer under “Add a machine”, or open it in Pocketop on the
              other phone. That phone can also scan the code.
            </Text>
            <Text kind="paragraph">Whoever has the link or the code gets in. Use it only for your own devices.</Text>
            <QrCode text={link} />
            <Button icon="share" label="Send the link" onPress={() => void Share.share({ message: link }).catch(console.warn)} />
            <Button
              kind="quiet"
              icon="copy"
              label="Copy the link"
              // It lets in whoever has it, so Android does not show it.
              onPress={() => void copy(link, true).then(() => say({ text: 'Copied' })).catch(console.warn)}
            />
            <Text kind="paragraph" color="textQuiet">{`It works once, for ${minutes(time)} more minutes.`}</Text>
          </View>
        </View>
      ) : null}
      {link && over ? <Result kind="note" text="This link has run out." /> : null}
      {left.length > 0 ? (
        <View>
          <SectionTitle title="Not in the link" />
          {left.map(({ name, why }, index) => (
            // Two machines can have the same name.
            <Result key={index} kind="wrong" text={`${name}: ${why}`} />
          ))}
        </View>
      ) : null}
      <View style={styles.inset}>
        <Button kind="quiet" label="Make a new link" onPress={onAgain} />
      </View>
    </>
  );
}

const styles = StyleSheet.create({ inset: { paddingHorizontal: space.margin, gap: 8 } });
