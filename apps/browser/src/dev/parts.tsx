// All shared parts with sample values on one page, only while the page is being worked on:
// /dev/parts.
import { share, size, speed } from '@pocketop/client/format.ts';
import type { Point } from '@pocketop/protocol';
import { useState } from 'react';

import { ScreenContext } from '../context.ts';
import { RANGES, type Range } from '../graph.ts';
import { Chips, Ranges, SearchField, Segmented } from '../parts/controls.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { NumberField, SelectField, SwitchField, TextField, TimeField } from '../parts/form.tsx';
import { Band, GraphGroup, RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, Fold, Item } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Failed, Nothing, NotAllowed, TooOld, Waiting } from '../parts/states.tsx';
import { Table } from '../parts/table.tsx';
import { say } from '../parts/toast.tsx';
import { connectionOf } from '../use.ts';

const MINUTE = 60_000;
const NAMES = ['nginx', 'postgres', 'redis', 'sshd', 'docker', 'caddy', 'backup', 'cron'];

/** Values that look measured, the same on every load, with an hour without any. */
function sample(range: Range, base: number, swing: number, seed: number): Point[] {
  const { span, points } = RANGES[range];
  const step = span / points;
  const to = Math.floor(Date.now() / step) * step;
  return Array.from({ length: points }, (_, i) => {
    const average = Math.max(0, base + swing * (Math.sin(i / 9 + seed) + Math.sin(i / 2.3 + seed * 2) / 3));
    return { time: to - (points - 1 - i) * step, average, peak: average * 1.3 };
  }).filter((_, i) => i < points * 0.55 || i > points * 0.68);
}

export default function Parts() {
  const connection = connectionOf('this');
  const [range, setRange] = useState<Range>('24h');
  const [chip, setChip] = useState<'all' | 'failed'>('all');
  const [filter, setFilter] = useState('');
  const [limit, setLimit] = useState(70);
  const [text, setText] = useState('');
  const [on, setOn] = useState(true);
  const [unit, setUnit] = useState('GB');
  const [severity, setSeverity] = useState<'warning' | 'critical'>('warning');
  const [from, setFrom] = useState('22:00');

  const to = Date.now();
  const time = { from: to - RANGES[range].span, to };
  const cpu = sample(range, 40, 25, 1);
  const hole = { from: time.from + RANGES[range].span * 0.55, to: time.from + RANGES[range].span * 0.68, why: 'asleep' as const };
  const screen = {
    machine: { id: 'this', name: 'sample' },
    connection,
    state: connection.getState(),
    online: true,
    old: false,
    gone: false,
    now: to,
    permissions: { kill: false, services: false, alerts: false, logs: false, settings: false, invite: false },
  };

  return (
    <ScreenContext value={screen}>
      <div className="machine">
        <div className="sheet page">
          <Section title="Choosing" aside={<Ranges value={range} onChange={setRange} ranges={['1h', '24h', '7d', '30d', '1y']} />}>
            <Chips label="Which" options={{ all: 'All', failed: 'Failed 2' }} value={chip} onChange={setChip} />
            <Segmented label="Unit" options={{ MB: 'MB', GB: 'GB' }} value={unit} onChange={setUnit} />
          </Section>

          <Section title="Graphs in a group">
            <Figures figures={[{ name: 'Average', value: '42%' }, { name: 'Peak', value: '83%' }]} />
            <GraphGroup range={time} onPick={(at) => say(`Picked ${new Date(at).toLocaleTimeString()}`)}>
              <RecordedGraph
                name="CPU"
                title="CPU"
                lines={[{ points: cpu }]}
                format={share}
                top={100}
                gaps={[hole]}
                marks={[{ time: time.from + RANGES[range].span * 0.3, severity: 'warning', text: 'nginx failed' }]}
                limit={{ value: limit, onChange: setLimit }}
              />
              <RecordedGraph
                name="Network"
                title="Network"
                lines={[
                  { name: 'Down', points: sample(range, 4e6, 3e6, 2) },
                  { name: 'Up', points: sample(range, 1e6, 7e5, 3) },
                ]}
                format={speed}
                base={1024}
                gaps={[hole]}
                height={140}
              />
              <RecordedGraph
                name="Memory"
                title="Memory"
                kind="layers"
                lines={[5, 3, 2, 1].map((gib, i) => ({ name: NAMES[i], points: sample(range, gib * 1024 ** 3, 5e8, i) }))}
                format={size}
                top={16 * 1024 ** 3}
                gaps={[hole]}
                height={160}
              />
            </GraphGroup>
          </Section>

          <Section title="One graph, bars and a limit below">
            <RecordedGraph
              name="Power"
              kind="bars"
              range={time}
              lines={[{ points: sample(range === '1h' ? '1h' : '7d', 20, 10, 4).filter((point) => point.time >= time.from) }]}
              format={(value) => `${value.toFixed(0)} W`}
            />
            <RecordedGraph name="Free space" range={time} lines={[{ points: sample(range, 50, 20, 5) }]} format={share} top={100} limit={{ value: 40, below: true, severity: 'critical', label: 'Below 40%' }} />
            <RecordedGraph name="Nothing" range={time} lines={[{ points: [] }]} format={share} height={80} />
          </Section>

          <Section title="Last 30 days">
            <Band
              range={{ from: to - 30 * 1440 * MINUTE, to }}
              label="Ran 97% of the last 30 days, failed twice"
              parts={[0, 8, 9, 20, 21].map((day, i, days) => ({
                from: to - (30 - day) * 1440 * MINUTE,
                to: to - (30 - (days[i + 1] ?? 30)) * 1440 * MINUTE,
                state: i % 2 ? ('failed' as const) : ('running' as const),
              }))}
            />
          </Section>

          <Section title="Entries" aside={<SearchField label="Filter" value={filter} onChange={setFilter} />}>
            <Item icon="service" name="An entry" second="With a second line" value={<b>12 MB</b>} />
            <Item icon="logs" name="One that does something" onClick={() => say('Done')} />
            <Fold items={NAMES} keyOf={(name) => name} first={3}>
              {(name) => <Item icon="program" name={name} />}
            </Fold>
            <Facts rows={[['Kernel', '7.3.7'], ['Address', '100.64.0.7:7677'], ['Left out', null]]} />
          </Section>

          <Section title="Table">
            <Table
              label="Ports"
              noun="ports"
              first={4}
              columns={[
                { id: 'name', name: 'Name', by: (row) => row.name },
                { id: 'port', name: 'Port', by: (row) => row.port, className: 'c-cpu' },
              ]}
              rows={NAMES.map((name, i) => ({ name, port: 80 + i * 111 }))}
              shows={(row) => row.name.includes(filter)}
              keyOf={(row) => row.name}
              initial={{ by: 'port', isDown: false }}
            >
              {(row) => (
                <tr key={row.name}>
                  <th scope="row">{row.name}</th>
                  <td className="c-cpu">
                    <b>{row.port}</b>
                  </td>
                </tr>
              )}
            </Table>
          </Section>

          <Section title="Form">
            <form className="form" onSubmit={(event) => event.preventDefault()}>
              <TextField label="Name" value={text} onChange={setText} error={text ? null : 'Give it a name.'} />
              <NumberField label="More than" value={String(limit)} onChange={(value) => setLimit(Number(value) || 0)} units={['MB', 'GB']} unit={unit} onUnit={setUnit} />
              <NumberField label="For" value="5" onChange={() => {}} unit="minutes" hint="Shorter spikes do not count." />
              <SelectField label="Severity" options={{ warning: 'Warning', critical: 'Critical' }} value={severity} onChange={setSeverity} />
              <TimeField label="Quiet from" value={from} onChange={setFrom} />
              <SwitchField label="Record containers" checked={on} onChange={setOn} hint="What each of them takes." />
            </form>
          </Section>

          <Section title="Questions">
            <div className="actions">
              <button
                className="button"
                onClick={() => askFirst({ title: 'Restart nginx?', text: 'It stops and starts again.', action: 'Restart', working: 'Restarting…', done: 'nginx was restarted', run: () => new Promise((resolve) => setTimeout(resolve, 1500)) })}
              >
                Ask first
              </button>
              <button
                className="button danger"
                onClick={() => askFirst({ title: 'End the process?', text: 'It loses what it has not saved.', action: 'End the process', danger: true, run: () => Promise.reject(new Error('The machine does not allow this.')) })}
              >
                One that fails
              </button>
              <button className="button primary" onClick={() => say('Saved')}>
                Toast
              </button>
            </div>
          </Section>

          <Section title="Waiting, nothing and failed">
            <Waiting rows={2} />
            <Nothing>No service has failed.</Nothing>
            <Failed text="The machine did not answer in time." onRetry={() => say('Asked again')} />
          </Section>

          <Section title="May not, and too old">
            <NotAllowed right="kill" />
            <NotAllowed right="logs" />
            <TooOld says="The version there is too old to show logs." />
          </Section>
        </div>
      </div>
    </ScreenContext>
  );
}
