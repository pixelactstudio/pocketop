// A list and, on an unfolded phone or a tablet, the page of the chosen row beside it. The list keeps
// its place in the tree, so folding does not start it anew.
import { use, useCallback, useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';

import { Beside, Choosing, type Chosen } from './choosing.ts';
import { useKept } from './kept.ts';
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
  const [choices, setChoices] = useKept<Record<string, { chosen: Chosen; round: number }>>('choices', () => ({}));
  const [{ seen, drafts }] = useKept('drafts', () => ({ seen: new Set<string>(), drafts: new Map<string, unknown>() }));
  const { chosen, round } = choices[list] ?? { chosen: null, round: 0 };
  const [held, setHeld] = useState(0);
  const hold = useCallback(() => {
    setHeld((count) => count + 1);
    return () => setHeld((count) => count - 1);
  }, []);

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
      {/* Folded, the page stays out of sight while a sheet of it is open: the sheet is still seen. */}
      {two || held > 0 ? (
        <View
          style={two ? { marginLeft: to - from, width: width - to } : styles.away}
          importantForAccessibility={two ? 'auto' : 'no-hide-descendants'}
        >
          {chosen ? (
            <PaneWidth value={two ? width - to : width}>
              <Beside key={`${JSON.stringify(chosen)} ${round}`} value={{ params: chosen.params, done, drafts, hold }}>
                {render(chosen)}
              </Beside>
            </PaneWidth>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flex: 1, flexDirection: 'row' },
  fill: { flex: 1 },
  // Beyond the edge and not `display: 'none'`: its sheet is only laid out while the page is.
  away: { position: 'absolute', left: '100%', top: 0, bottom: 0, width: '100%' },
});
