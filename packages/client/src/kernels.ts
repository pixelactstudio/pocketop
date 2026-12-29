/** The longterm versions that kernel.org still takes care of, from kernel.org/category/releases.html. */
export const LONGTERM = ['6.1', '6.6', '6.12', '6.18', '7.3'];
export const LONGTERM_CHECKED = '2026-12-25';

/** `6.12` of `6.12.63-amd64`. Windows has versions such as `25H2`, which stay as they are. */
export function shortKernel(kernel: string): string {
  return /^\d+\.\d+/.exec(kernel)?.[0] ?? kernel;
}

/** For the sign LTS. Only on Linux: Darwin counts its kernels in the same way. */
export function isLongterm(kernel: string | null, system: string): boolean {
  return kernel !== null && !/^(Windows|macOS)/i.test(system) && LONGTERM.includes(shortKernel(kernel));
}
