import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Alert, ScrollView } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { remove, rename } from '@/machines';
import { Button, Card, Fact, Field, styles as shared, Text } from '@/ui/kit';
import { MachineRoute, useEntry } from '@/ui/machine';

export default function Route() {
  return (
    <MachineRoute>
      <Edit />
    </MachineRoute>
  );
}

function Edit() {
  const { machine } = useEntry();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const [name, setName] = useState(machine.name);
  const [tags, setTags] = useState(machine.tags.join(', '));

  const save = () => {
    rename(machine.fingerprint, name.trim() || machine.name, tags.split(','));
    router.back();
  };
  const ask = () =>
    Alert.alert(
      `Remove ${machine.name}?`,
      'This phone forgets the machine and deletes its key. To connect again, you have to pair again.',
      [
        { text: 'Cancel', style: 'cancel' },
        {
          text: 'Remove',
          style: 'destructive',
          onPress: () => {
            router.dismissTo('/');
            remove(machine.fingerprint).catch((error: Error) =>
              Alert.alert('The key was not deleted', `The machine is removed from the list. ${error.message}`),
            );
          },
        },
      ],
    );

  return (
    <ScrollView
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={[shared.content, { paddingBottom: insets.bottom + 16 }]}
    >
      <Field label="Name" value={name} onChangeText={setName} maxLength={64} />
      <Field
        label="Tags, separated by commas"
        value={tags}
        onChangeText={setTags}
        placeholder="home, server"
        autoCapitalize="none"
        maxLength={300}
      />
      <Button kind="filled" label="Save" onPress={save} />
      <Card>
        <Fact name={machine.hosts.length > 1 ? 'Addresses' : 'Address'} value={machine.hosts.join('\n')} />
        <Fact name="Certificate" value={machine.fingerprint.slice(0, 16)} />
        <Fact name="ID of this phone" value={machine.device} />
      </Card>
      <Button kind="danger" icon="delete" label="Remove this machine" onPress={ask} />
      <Text size="small" color="muted" style={shared.center}>
        The machine keeps this phone in its list until you run “pocketop devices revoke {machine.device}” there.
      </Text>
    </ScrollView>
  );
}
