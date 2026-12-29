// Which temperature sensors belong to what. Imports no React, for the tests.
import type { Temperature } from '@pocketop/protocol';

/** The sensors of a processor, by the names of the drivers that read them. */
const PROCESSOR = /k10temp|coretemp|zenpower|cpu_thermal|\bTctl\b|\bTdie\b|Package id/i;

/** The highest temperature of the processor, or null where no sensor is known to be its own. */
export function processorHeat(sensors: Temperature[]): number | null {
  const found = sensors.filter(({ label }) => PROCESSOR.test(label)).map(({ celsius }) => celsius);
  return found.length ? Math.max(...found) : null;
}
