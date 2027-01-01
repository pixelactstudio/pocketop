// Which temperature sensors belong to what, how close they are to their limit, and their names.
import type { Temperature } from '@pocketop/protocol';

/** The sensors of a processor, by the names of the drivers that read them. */
// A thermal zone of Windows mostly is what the firmware measures there. Some laptops name other places.
const PROCESSOR = /^thermal zone (?!BAT|CHG|EXT|GFX|GPU|LOC|PCH)|k10temp|coretemp|zenpower|cpu[-_]thermal|\bTctl\b|\bTdie\b|Package id/i;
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

/**
 * What a sensor belongs to, and then what tells it apart where a machine has several of that kind, such as
 * the model of a drive.
 */
const NAMES: readonly (readonly [RegExp, (found: string[]) => readonly [name: string, which?: string]])[] = [
  [/^coretemp Core (\d+)$/, ([core]) => [`Processor, core ${core}`]],
  [/^coretemp ([EP])-Core (\d+)$/, ([kind, core]) => [`Processor, ${kind}-core ${core}`]],
  [/^k10temp Tccd(\d+)$/, ([die]) => [`Processor, die ${die}`]],
  [/^(?:k10temp|zenpower) \w+$|^coretemp Package id \d+$|^cpu[-_]thermal(?: temp1)?$/, () => ['Processor']],
  [/^nvme Sensor (\d+)(?: (.+))?$/, ([sensor, model]) => [`SSD, sensor ${sensor}`, model]],
  [/^nvme(?: Composite| temp1)?(?: (.+))?$/, ([model]) => ['SSD', model]],
  [/^drivetemp (?:temp1|(.+))$/, ([model]) => ['Disk', model]],
  [/^(?:amdgpu edge|nouveau temp1|radeon temp1)$/, () => ['Graphics card']],
  [/^amdgpu junction$/, () => ['Graphics card, hottest spot']],
  [/^amdgpu mem$/, () => ['Graphics card, memory']],
  // Those of LibreHardwareMonitor, which the agent reads on Windows.
  [/^(?:nvidia|i915) GPU Core$/, () => ['Graphics card']],
  [/^(?:amdgpu|nvidia|i915) GPU (.+)$/, ([place]) => [`Graphics card, ${place}`]],
  [/^(?:spd5118|jc42) temp1$/, () => ['Memory']],
  [/^(?:iwlwifi|ath1\dk|mt7\d|rtw8)\S* temp1$/, () => ['Wi-Fi']],
  [/^(?:r8169|igc|ixgbe|atlantic)\b.* temp1$|^(?:r8169|igc)_\S* temp1$/, () => ['Network card']],
  [/^pch_\S+ temp1$/, () => ['Chipset']],
  [/^acpitz temp(\d+)$/, ([sensor]) => ['Mainboard', `sensor ${sensor}`]],
  [/^thermal zone CPU/, () => ['Processor']],
  [/^thermal zone (?:GFX|GPU)/, () => ['Graphics card']],
  [/^thermal zone (?:BAT|CHG)/, () => ['Battery']],
  [/^thermal zone ((?:EXT|LOC|PCH).*)$/, ([zone]) => ['Mainboard', zone]],
  [/^thermal zone (.+)$/, ([zone]) => ['Around the processor', zone]],
  // The chips that watch a mainboard. What their other inputs measure is up to its maker.
  [/^(?:nct|it8|f7|w83)\w* SYSTIN$/, () => ['Mainboard']],
  [/^(?:nct|it8|f7|w83)\w* CPUTIN$/, () => ['Processor socket']],
  [/^(?:nct|it8|f7|w83|asusec|gigabyte_wmi)\w* (.+)$/, ([input]) => [`Mainboard, ${input}`]],
];

const FANS: typeof NAMES = [
  [/cpu|processor/i, () => ['Processor fan']],
  [/^(?:amdgpu|nouveau|radeon)\b|gpu|video/i, () => ['Graphics card fan']],
  [/ fan(\d+)$/, ([fan]) => [`Fan ${fan}`]],
];

/** The name of one, and the longer one for where the first is taken. Nothing where nobody knows better. */
function named(kinds: typeof NAMES, label: string, number: RegExp): readonly [string, string?] | null {
  const [, own = label, twin] = number.exec(label) ?? [];
  const numbered = (name: string) => (twin ? `${name} ${twin}` : name);
  for (const [kind, nameOf] of kinds) {
    const found = kind.exec(own);
    if (!found) continue;
    const [name, which] = nameOf(found.slice(1));
    return [numbered(name), which && numbered(`${name}, ${which}`)];
  }
  return null;
}

// The agent numbers those with the same name: `spd5118 temp1 #2`, and `amdgpu fan1 2`.
const sensor = (label: string) => named(NAMES, label, /^(.*?) #(\d+)$/);
const fan = (label: string) => named(FANS, label, /^(.*\D.*) (\d+)$/) ?? ([/fan/i.test(label) ? label : `Fan, ${label}`] as const);

/** Names for all of a machine. Those that would be called the same get the longer name, or keep their labels. */
function distinct(labels: string[], nameOf: typeof sensor): Map<string, string> {
  const names = labels.map((label) => nameOf(label) ?? [label]);
  const isOnly = (place: 0 | 1, name: string) => names.filter((one) => one[place] === name).length === 1;
  return new Map(
    labels.map((label, i) => {
      const [name, longer] = names[i]!;
      return [label, isOnly(0, name) ? name : longer && isOnly(1, longer) ? longer : label];
    }),
  );
}

/** `Processor` for `k10temp Tctl`. The label itself where nobody knows better. */
export const sensorName = (label: string): string => sensor(label)?.[0] ?? label;

/** The names of all sensors of a machine. No two are the same. */
export const sensorNames = (labels: string[]): Map<string, string> => distinct(labels, sensor);

/** The names of all fans of a machine: `Processor fan` for `asus cpu_fan`. */
export const fanNames = (labels: string[]): Map<string, string> => distinct(labels, fan);

/** The ends of a scale of temperatures around a limit, such as 30 and 100 °C. */
export function around(limit: number | null, values: number[]): { top: number; bottom: number } {
  const top = Math.ceil((Math.max(limit === null ? 0 : limit + 5, ...values) || 90) / 10) * 10;
  const bottom = Math.floor(Math.min(30, ...values) / 10) * 10;
  return { top, bottom };
}
