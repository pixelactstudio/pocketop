// Which temperature sensors belong to what. Imports no React, for the tests.
import type { Temperature } from '@pocketop/protocol';

/** The sensors of a processor, by the names of the drivers that read them. */
const PROCESSOR = /k10temp|coretemp|zenpower|cpu_thermal|\bTctl\b|\bTdie\b|Package id/i;

/** The highest temperature of the processor, or null where no sensor is known to be its own. */
export function processorHeat(sensors: Temperature[]): number | null {
  const found = sensors.filter(({ label }) => PROCESSOR.test(label)).map(({ celsius }) => celsius);
  return found.length ? Math.max(...found) : null;
}

/** The ends of a scale of temperatures around a limit, such as 30 and 100 °C. */
export function around(limit: number | null, values: number[]): { top: number; bottom: number } {
  const top = Math.ceil((Math.max(limit === null ? 0 : limit + 5, ...values) || 90) / 10) * 10;
  const bottom = Math.floor(Math.min(30, ...values) / 10) * 10;
  return { top, bottom };
}
