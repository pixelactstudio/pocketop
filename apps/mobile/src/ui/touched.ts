// When somebody last touched the app. Motion that only looks good rests some time after that, so
// that a phone that lies open does not draw for nobody.

const AWAY_MS = 60_000;
let last = Date.now();

export const touched = (): void => void (last = Date.now());

/** Not for rendering: nothing renders again when it changes. Ask with each new value. */
export const isAway = (): boolean => Date.now() - last > AWAY_MS;
