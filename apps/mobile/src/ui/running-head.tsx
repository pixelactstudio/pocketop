// The number above a list of the tab Running, with what can be done with the list.
import { StyleSheet, View } from 'react-native';
import { count } from '@pocketop/client/format.ts';

import { IconButton } from './button.tsx';
import { Headline } from './stage.tsx';

/** `412 processes`. */
export function CountHead({
  total,
  one,
  many = `${one}s`,
  old,
  tree,
  onSearch,
}: {
  total: number;
  one: string;
  many?: string;
  old: boolean;
  /** Only the processes can stand as a tree. */
  tree?: { on: boolean; onChange: (on: boolean) => void };
  onSearch: () => void;
}) {
  return (
    <Headline value={count(total)} unit={total === 1 ? one : many} old={old}>
      <View style={styles.actions}>
        {tree ? (
          <IconButton
            icon={tree.on ? 'running' : 'tree'}
            label={tree.on ? 'Show as a list' : 'Show as a tree'}
            onPress={() => tree.onChange(!tree.on)}
          />
        ) : null}
        <IconButton icon="search" label={`Search ${many}`} onPress={onSearch} />
      </View>
    </Headline>
  );
}

const styles = StyleSheet.create({ actions: { flexDirection: 'row', alignItems: 'center' } });
