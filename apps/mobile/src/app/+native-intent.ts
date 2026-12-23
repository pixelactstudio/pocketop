/** Hands a pairing link over as it is, so that the one parser for links decides about it. */
export function redirectSystemPath({ path }: { path: string }): string {
  return /^pocketop:\/\/pair\b/i.test(path) ? `/pair?link=${encodeURIComponent(path)}` : path;
}
