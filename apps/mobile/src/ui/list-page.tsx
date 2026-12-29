// A list and, on an unfolded phone or a tablet, the page of the chosen row beside it. The list keeps
// its place in the tree, so folding does not start it anew.
import { use, useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';

import { Beside, Choosing, type Chosen } from './choosing.ts';
import { PaneWidth, Rail, useForm } from './panes.ts';
import { useTheme } from './theme.ts';

export function ListAndPage({
  list = '',
  when = true,
  render,
  children,
}: {
  /** Names the list where one screen has several. Each keeps its own choice. */
  list?: string;
  /** False while there is nothing to choose from: then the page splits as others do. */
  when?: boolean;
  /** The page of the chosen row. */
  render: (chosen: Chosen) => ReactNode;
  /** The page with the list. */
  children: ReactNode;
}) {
  const { form, from, to, width } = useForm();
  const rail = use(Rail);
  const theme = useTheme();
  const two = when && (form === 'open' || form === 'wide');
  const [choices, setChoices] = useState<Record<string, { chosen: Chosen; round: number }>>({});
  const [{ seen, drafts }] = useState(() => ({ seen: new Set<string>(), drafts: new Map<string, unknown>() }));
  const { chosen, round } = choices[list] ?? { chosen: null, round: 0 };

  const choose = (next: Chosen) => setChoices((all) => ({ ...all, [list]: { chosen: next, round: 0 } }));
  // A new round starts the page anew. Not if another row was chosen in the meantime.
  const done = (next?: Chosen) =>
    setChoices((all) =>
      chosen && all[list]?.chosen === chosen ? { ...all, [list]: { chosen: next ?? chosen, round: round + 1 } } : all,
    );

  return (
    <View style={[styles.row, { backgroundColor: theme.stage }]}>
      <View style={two ? { width: from - rail } : styles.fill}>
        <Choosing value={two ? { chosen, choose, seen } : null}>
          <PaneWidth value={two ? from - rail : null}>{children}</PaneWidth>
        </Choosing>
      </View>
      {two ? (
        <View style={{ marginLeft: to - from, width: width - to }}>
          {chosen ? (
            <PaneWidth value={width - to}>
              <Beside key={`${JSON.stringify(chosen)} ${round}`} value={{ params: chosen.params, done, drafts }}>
                {render(chosen)}
              </Beside>
            </PaneWidth>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({ row: { flex: 1, flexDirection: 'row' }, fill: { flex: 1 } });
