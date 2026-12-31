// Which temperature sensors belong to what, how close they are to their limit, and their names.
import type { Temperature } from '@pocketop/protocol';

/** The sensors of a processor, by the names of the drivers that read them. */
const PROCESSOR = /k10temp|coretemp|zenpower|cpu[-_]thermal|\bTctl\b|\bTdie\b|Package id/i;
const DISK = /^(nvme|drivetemp)\b/i;
const GRAPHICS = /graphics|gpu|radeon|nvidia|nouveau|junction/i;

/** Whether a sensor belongs to the processor. */
export const isProcessor = (label: string): boolean => PROCESSOR.test(label);

const hottestOf = (sensors: Temperature[], kind: RegExp): Temperature | null =>
  sensors.reduce<Temperature | null>(
    (best, one) => (kind.test(one.label) && (!best || one.celsius > best.celsius) ? one : best),
    null,
  );

/** The hottest sensor of the processor, or null where none is known to be its own. */
export const processorSensor = (sensors: Temperature[]): Temperature | null => hottestOf(sensors, PROCESSOR);

/** The highest temperature of the processor. */
export const processorHeat = (sensors: Temperature[]): number | null => processorSensor(sensors)?.celsius ?? null;

/** The hottest sensor of all disks. */
export const diskSensor = (sensors: Temperature[]): Temperature | null => hottestOf(sensors, DISK);

/** The sensor for where only one has room: that of the processor, unless another is close to its limit. */
export function mainSensor(sensors: Temperature[]): Temperature | null {
  const left = ({ critical, celsius }: Temperature) => (critical === null ? Infinity : critical - celsius);
  const nearest = sensors.reduce<Temperature | null>((best, one) => (!best || left(one) < left(best) ? one : best), null);
  if (nearest && nearLimit(nearest.celsius, nearest.critical)) return nearest;
  return processorSensor(sensors) ?? nearest;
}

/** The limit of a graphics card, which only its sensors tell. */
export const graphicsLimit = (sensors: Temperature[]): number | null =>
  sensors.find(({ label, critical }) => critical !== null && GRAPHICS.test(label))?.critical ?? null;

/** So many degrees below its limit, a temperature is worth a look. */
const NEAR = 10;

/** Whether a temperature is close to its limit, or has reached it. */
export function nearLimit(celsius: number, limit: number | null): 'warning' | 'critical' | undefined {
  if (limit === null || celsius < limit - NEAR) return undefined;
  return celsius < limit ? 'warning' : 'critical';
}

/** The parts of a label that say more than its driver does. */
const NAMES: readonly (readonly [RegExp, (found: string[]) => string])[] = [
  [/^coretemp Core (\d+)$/, ([core]) => `Processor, core ${core}`],
  [/^k10temp Tccd(\d+)$/, ([die]) => `Processor, die ${die}`],
  [/^(?:k10temp|zenpower) \w+$|^coretemp Package id \d+$|^cpu[-_]thermal(?: temp1)?$/, () => 'Processor'],
  [/^nvme Sensor (\d+)(?: (.+))?$/, ([sensor, model]) => `${model || 'SSD'}, sensor ${sensor}`],
  [/^nvme (?:Composite|temp1)(?: (.+))?$/, ([model]) => model || 'SSD'],
  [/^drivetemp (?:temp1|(.+))$/, ([model]) => model || 'Disk'],
  [/^(?:amdgpu edge|nouveau temp1|radeon temp1)$/, () => 'Graphics card'],
  [/^amdgpu junction$/, () => 'Graphics card, hottest spot'],
  [/^amdgpu mem$/, () => 'Graphics card, memory'],
  [/^(?:spd5118|jc42) temp1$/, () => 'Memory'],
  [/^iwlwifi\S* temp1$/, () => 'Wi-Fi'],
];

/** `Processor` for `k10temp Tctl`. The label itself where nobody knows better. */
export function sensorName(label: string): string {
  // The agent numbers sensors with the same name: `spd5118 temp1 #2`.
  const [, own = label, twin] = /^(.*?)(?: #(\d+))?$/.exec(label) ?? [];
  for (const [kind, name] of NAMES) {
    const found = kind.exec(own);
    if (found) return `${name(found.slice(1))}${twin ? ` ${twin}` : ''}`;
  }
  return label;
}

/** The names of all sensors of a machine. Two that would be called the same keep their labels. */
export function sensorNames(labels: string[]): Map<string, string> {
  const names = labels.map(sensorName);
  return new Map(labels.map((label, i) => [label, names.indexOf(names[i]!) === names.lastIndexOf(names[i]!) ? names[i]! : label]));
}

/** The ends of a scale of temperatures around a limit, such as 30 and 100 °C. */
export function around(limit: number | null, values: number[]): { top: number; bottom: number } {
  const top = Math.ceil((Math.max(limit === null ? 0 : limit + 5, ...values) || 90) / 10) * 10;
  const bottom = Math.floor(Math.min(30, ...values) / 10) * 10;
  return { top, bottom };
}
