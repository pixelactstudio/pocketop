// The same short forms as in the terminal interface, with a space before the unit.

/** Sizes in powers of 1024: `512 B`, `1.5 K`, `11.2 G`. */
export function bytes(value: number): string {
  let size = Math.max(0, value);
  for (const unit of ['B', 'K', 'M', 'G', 'T']) {
    // 999.5 would print as four digits.
    if (size < 999.5) return `${unit === 'B' || size >= 99.95 ? size.toFixed(0) : size.toFixed(1)} ${unit}`;
    size /= 1024;
  }
  return `${size.toFixed(1)} P`;
}

export function rate(bytesPerSecond: number): string {
  return `${bytes(bytesPerSecond)}/s`;
}

export function percentage(value: number): string {
  return `${value > 0 && value < 9.95 ? value.toFixed(1) : value.toFixed(0)} %`;
}

export function celsius(value: number): string {
  return `${value.toFixed(0)} °C`;
}

/** The two largest units: `3d 4h`, `4h 12m`, `12m 05s`. */
export function duration(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const two = (value: number) => String(value).padStart(2, '0');
  const [days, hours] = [Math.floor(total / 86_400), Math.floor(total / 3600) % 24];
  const minutes = Math.floor(total / 60) % 60;
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${two(minutes)}m`;
  return `${minutes}m ${two(total % 60)}s`;
}

/** CPU time: `850 ms`, `12.4 s`, or like a duration. */
export function cpuTime(milliseconds: number): string {
  if (milliseconds < 1000) return `${milliseconds.toFixed(0)} ms`;
  if (milliseconds < 60_000) return `${(milliseconds / 1000).toFixed(1)} s`;
  return duration(milliseconds / 1000);
}

export function ago(time: number, now: number): string {
  const seconds = (now - time) / 1000;
  if (seconds < 60) return 'just now';
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} h ago`;
  const days = Math.floor(seconds / 86_400);
  return days === 1 ? 'yesterday' : `${days} days ago`;
}

/** `14:32` today, otherwise with the date. Follows the language of the phone. */
export function moment(time: number, now: number): string {
  const date = new Date(time);
  const clock = date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  if (date.toDateString() === new Date(now).toDateString()) return clock;
  return `${date.toLocaleDateString([], { day: 'numeric', month: 'short' })}, ${clock}`;
}

// The forms of the new design. A large number stands apart from its unit, so each kind of value has
// a function that gives both, and one that writes them together.

export type Amount = { number: string; unit: string };

const together = ({ number, unit }: Amount): string => `${number} ${unit}`;

/** With commas: `17,300`. */
export function count(value: number): string {
  return value.toFixed(0).replace(/\B(?=(\d{3})+$)/g, ',');
}

/** `1 process`, `3 processes`. */
export function plural(value: number, one: string, many = `${one}s`): string {
  return `${count(value)} ${Math.round(value) === 1 ? one : many}`;
}

/** One digit behind the point, unless there are two before it already. */
const short = (value: number, limit = 99.95): string =>
  value < limit ? value.toFixed(1) : count(value);

const SIZE_UNITS = ['B', 'kB', 'MB', 'GB', 'TB', 'PB'];

/** `18 MB`, `39.0 GB`, `260 GB`. */
export function sizeParts(bytes: number): Amount {
  let value = Math.max(0, bytes);
  let index = 0;
  while (value >= 999.5 && index < SIZE_UNITS.length - 1) {
    value /= 1024;
    index++;
  }
  return { number: index < 3 ? count(value) : short(value), unit: SIZE_UNITS[index]! };
}

export const size = (bytes: number): string => together(sizeParts(bytes));

const MB = 1024 ** 2;
const GB = 1024 ** 3;
const TB = 1024 ** 4;

/** `38 kB/s`, `8.4 MB/s`, `214 MB/s`. */
export function speedParts(bytesPerSecond: number): Amount {
  const value = Math.max(0, bytesPerSecond);
  const unit = value < 0.095 * MB ? 'kB' : value < 999.5 * MB ? 'MB' : 'GB';
  return { number: speedIn(value, unit), unit: `${unit}/s` };
}

function speedIn(value: number, unit: 'kB' | 'MB' | 'GB'): string {
  if (unit === 'kB') return count(value / 1024);
  return short(value / (unit === 'MB' ? MB : GB), 9.95);
}

export const speed = (bytesPerSecond: number): string => together(speedParts(bytesPerSecond));

/** Two speeds with one unit: `0.4 down, 37 MB/s up`. */
export function speeds(first: number, second: number, names: readonly [string, string]): string {
  const { unit } = speedParts(Math.max(first, second));
  const number = (value: number) => speedIn(Math.max(0, value), unit.slice(0, 2) as 'kB' | 'MB' | 'GB');
  return `${number(first)} ${names[0]}, ${number(second)} ${unit} ${names[1]}`;
}

/** What a disk does: `186 MB/s read, 52 written`, `31 MB/s read` or `Idle`. */
export function diskUse(read: number, written: number): string {
  const { unit } = speedParts(Math.max(read, written));
  const number = (value: number) => speedIn(value, unit.slice(0, 2) as 'kB' | 'MB' | 'GB');
  // What would read as zero is left out, also beside a much larger one.
  const [reads, writes] = [read, written].map((value) => value >= 512 && Number(number(value)) > 0);
  if (!reads && !writes) return 'Idle';
  if (!writes) return `${speed(read)} read`;
  if (!reads) return `${speed(written)} written`;
  return `${number(read)} ${unit} read, ${number(written)} written`;
}

/** How much there is of something: `64 GB`, `7.6 GB`, `16.0 TB`. */
export function capacity(bytes: number): string {
  if (bytes >= 999.5 * GB || bytes < 0.9995 * GB) return size(bytes);
  const value = bytes / GB;
  return `${value < 9.95 ? value.toFixed(1).replace('.0', '') : count(value)} GB`;
}

/** `14.6 of 16.0 TB`, `290 of 476 GB`. Both in the unit of the whole. */
export function partOf(part: number, whole: number): string {
  const total = capacity(whole);
  const unit = { MB, GB, TB }[total.split(' ')[1]!];
  return unit ? `${unit === MB ? count(part / MB) : short(part / unit)} of ${total}` : `${size(part)} of ${total}`;
}

/** `1.4 of 16.0 TB free`. */
export const free = (used: number, total: number): string =>
  `${partOf(Math.max(0, total - used), total)} free`;

/** `6.1 cores`, `0.31 cores`, `0.003 cores`, `0 cores`. From percent of one core. */
export function coresParts(percentOfOne: number): Amount {
  const value = Math.max(0, percentOfOne) / 100;
  const number =
    value < 0.0005
      ? '0'
      : value >= 0.995
        ? short(value)
        : value >= 0.095
          ? value.toFixed(2).replace(/0$/, '')
          : String(Number(value.toPrecision(1)));
  return { number, unit: 'cores' };
}

export const cores = (percentOfOne: number): string => together(coresParts(percentOfOne));

/**
 * `91%`, `0.5%`. Rounded down like in the messages of the agent, so a disk with space left is never
 * 100% full.
 */
export function share(percent: number): string {
  if (percent > 0 && percent < 0.95) return `${Math.max(0.1, percent).toFixed(1)}%`;
  // 0.29 * 100 is a little less than 29.
  return `${count(Math.floor(percent + 1e-9))}%`;
}

/** How a disk is called in a row: `Disk /`, `Disk C:`, or its mount such as `/srv/media`. */
export function diskName(mount: string): string {
  const letter = /^([A-Za-z]:)\\?$/.exec(mount)?.[1];
  return mount === '/' || letter ? `Disk ${letter ?? mount}` : mount;
}

/** With a digit where it says something: `99.5%`, `100%`. */
export const shareExactly = (percent: number): string => `${percent.toFixed(1).replace('.0', '')}%`;

export type Scale = 'C' | 'F';

export function heatParts(celsius: number, scale: Scale): Amount {
  const value = scale === 'F' ? celsius * 1.8 + 32 : celsius;
  return { number: String(Math.round(value)), unit: `°${scale}` };
}

/** `61 °C`, `142 °F`. */
export const heat = (celsius: number, scale: Scale): string => together(heatParts(celsius, scale));

/** A difference between two temperatures: `34°`. */
export const degrees = (celsius: number, scale: Scale): string =>
  `${Math.round(scale === 'F' ? celsius * 1.8 : celsius)}°`;

/** `142 W`, or with a digit for a battery: `11.4 W`. */
export const power = (watts: number, digits = 0): string => `${watts.toFixed(digits)} W`;

/** `0.43 kWh`, `78.2 kWh`. */
export function energyParts(kwh: number): Amount {
  return { number: kwh < 0.995 ? kwh.toFixed(2) : short(kwh, 999.95), unit: 'kWh' };
}

export const energy = (kwh: number): string => together(energyParts(kwh));

/** `23.46 €`. */
export function moneyParts(amount: number, currency: string): Amount {
  const [whole, cents] = amount.toFixed(2).split('.');
  return { number: `${count(Number(whole))}.${cents}`, unit: currency };
}

export const money = (amount: number, currency: string): string => together(moneyParts(amount, currency));

/** CPU time: `17,300 h`, `7.0 h`, `12 min`. */
export function cpuHours(milliseconds: number): string {
  // A young agent has seconds only, and "0 min" beside a share of them says nothing.
  if (milliseconds < 60_000) return `${count(milliseconds / 1000)} s`;
  const hours = milliseconds / 3_600_000;
  return hours < 0.05 ? `${count(milliseconds / 60_000)} min` : `${short(hours, 9.95)} h`;
}

/** How long something took, in milliseconds: `2 h 54 min`, `5 d 20 h`, `52 min`, `30 s`. */
export function span(milliseconds: number): string {
  const seconds = Math.max(0, Math.floor(milliseconds / 1000));
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
  const parts =
    days > 0 ? [[days, 'd'], [hours, 'h']] : [[hours, 'h'], [minutes % 60, 'min']];
  return parts
    .filter(([value]) => value !== 0)
    .map(([value, unit]) => `${value} ${unit}`)
    .join(' ');
}

/** `UTC+01:00`, of a clock that is so many minutes ahead of UTC. */
export function offsetName(minutes: number): string {
  const [hours, rest] = [Math.floor(Math.abs(minutes) / 60), Math.abs(minutes) % 60];
  return `UTC${minutes < 0 ? '-' : '+'}${two(hours)}:${two(rest)}`;
}

/** `43 days`, `2 hours`. */
export function uptime(seconds: number): string {
  if (seconds >= 86_400) return plural(Math.floor(seconds / 86_400), 'day');
  if (seconds >= 3600) return plural(Math.floor(seconds / 3600), 'hour');
  return plural(Math.floor(seconds / 60), 'minute');
}

const PERIOD = /^(\d+(?:\.\d+)?)\s*(ms|s|m|h|d|y)$/;
const PERIOD_MS = { ms: 1, s: 1000, m: 60_000, h: 3_600_000, d: 86_400_000, y: 365 * 86_400_000 };

/** The times of the config file, such as `10m`. Null when it is none. */
export function periodMs(text: string): number | null {
  const [, number, unit] = PERIOD.exec(text.trim()) ?? [];
  return number ? Number(number) * PERIOD_MS[unit as keyof typeof PERIOD_MS] : null;
}

/** `10m` as `10 min`, `14d` as `14 days`. What is no time stays as it is. */
export function period(text: string): string {
  const [, number, unit] = PERIOD.exec(text.trim()) ?? [];
  if (!number) return text;
  if (unit === 'd') return `${number} ${number === '1' ? 'day' : 'days'}`;
  if (unit === 'y') return `${number} ${number === '1' ? 'year' : 'years'}`;
  return `${number} ${unit === 'm' ? 'min' : unit}`;
}

// The app speaks English, so the names of days and months do too, whatever the phone speaks.
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const two = (value: number) => String(value).padStart(2, '0');

export const weekday = (time: number): string => DAYS[new Date(time).getDay()]!;
export const month = (time: number): string => MONTHS[new Date(time).getMonth()]!;

/** `08:14`. */
export function clock(time: number): string {
  const date = new Date(time);
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

/** `08:13:22`. */
export const clockExactly = (time: number): string => `${clock(time)}:${two(new Date(time).getSeconds())}`;

/** `23 Dec`. */
export const date = (time: number): string => `${new Date(time).getDate()} ${month(time)}`;

/** `23 Dec 2025`. */
export const dateAndYear = (time: number): string => `${date(time)} ${new Date(time).getFullYear()}`;

/** `Wed 23 Dec`. */
export const day = (time: number): string => `${weekday(time)} ${date(time)}`;

/** The start of the day, plus some days. Days with a change of the clock are not 24 hours long. */
export function midnight(time: number, plus = 0): number {
  const date = new Date(time);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + plus).getTime();
}

/** With seven or more days between, the name of the day would be wrong. */
const isNear = (time: number, now: number) => time >= midnight(now, -6) && time < midnight(now, 7);

/** `05:20` today, `Tue 17:40` in this week, otherwise `Fri 21 Aug 14:10`. */
export function when(time: number, now: number): string {
  if (midnight(time) === midnight(now)) return clock(time);
  if (isNear(time, now)) return `${weekday(time)} ${clock(time)}`;
  const isThisYear = new Date(time).getFullYear() === new Date(now).getFullYear();
  return `${isThisYear ? day(time) : dateAndYear(time)} ${clock(time)}`;
}

/** `since 05:20`, `since Tue 17:40`, `since 10 Nov`. */
export function since(time: number, now: number): string {
  if (isNear(time, now)) return `since ${when(time, now)}`;
  const isThisYear = new Date(time).getFullYear() === new Date(now).getFullYear();
  return `since ${isThisYear ? date(time) : dateAndYear(time)}`;
}

/** `25 Aug`, `16 to 23 Dec`, `30 Nov to 3 Dec`. */
export function dates(from: number, to: number): string {
  if (midnight(from) === midnight(to)) return date(from);
  const isOneMonth = month(from) === month(to) && new Date(from).getFullYear() === new Date(to).getFullYear();
  return `${isOneMonth ? new Date(from).getDate() : date(from)} to ${date(to)}`;
}

/** `phone and family`, `a, b and c`. */
export function listed(names: string[]): string {
  return names.length < 2 ? names.join('') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
}
