import { useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { tagsOf } from '@pocketop/client/order.ts';

import { rename, useMachines } from '@/machines';
import { Field } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Button, Chip } from '@/ui/button';
import { useEntry } from '@/ui/machine';
import { Page } from '@/ui/page';
import { Sheet } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

export default function Edit() {
  const { machine } = useEntry();
  const router = useRouter();
  const machines = useMachines();
  const [name, setName] = useState(machine.name);
  const [tags, setTags] = useState(machine.tags.join(', '));

  const chosen = tags.split(',').map(clean).filter(Boolean);
  const known = tagsOf(machines.map((entry) => ({ ...entry.machine, status: 'off' as const, mark: null })));
  const toggle = (tag: string) =>
    setTags((chosen.includes(tag) ? chosen.filter((one) => one !== tag) : [...chosen, tag]).join(', '));
  const save = () => {
    rename(machine.fingerprint, name.trim() || machine.name, tags.split(','));
    router.back();
  };

  return (
    <Page top={<TopBar title="Rename and tags" sub={machine.name} onBack={() => router.back()} />}>
      <Sheet style={styles.sheet}>
        <Field label="Name" value={name} onChangeText={setName} maxLength={64} />
        <Field
          label="Tags, separated by commas"
          value={tags}
          onChangeText={setTags}
          placeholder="home, server"
          autoCapitalize="none"
          maxLength={300}
          onSubmitEditing={save}
        />
        {known.length > 0 ? (
          <View style={styles.chips}>
            {known.map(({ tag }) => (
              <Chip key={tag} label={tag} chosen={chosen.includes(tag)} check onPress={() => toggle(tag)} />
            ))}
          </View>
        ) : null}
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          Only this app uses the name and the tags. The machine keeps its own name.
        </Text>
        <View style={styles.save}>
          <Button label="Save" onPress={save} />
        </View>
      </Sheet>
    </Page>
  );
}

const styles = StyleSheet.create({
  sheet: { gap: 0 },
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: 3, paddingHorizontal: space.margin, paddingVertical: 8 },
  note: { paddingHorizontal: space.margin, paddingTop: 4 },
  save: { paddingHorizontal: space.margin, paddingTop: 20 },
});
