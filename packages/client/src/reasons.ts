/** What went wrong, and what the user can do about it. The agent and the native module name it. */
const REASONS: Record<string, string> = {
  // The machine said no.
  code: 'The code is wrong, was already used, or is older than five minutes. Run “pocketop pair” on the machine and use the new code.',
  unknown:
    'The machine does not know this phone any more. Run “pocketop pair” on it and pair again.',
  signature:
    'The machine could not verify the key of this phone. Remove it here, then pair again with “pocketop pair”.',
  limit: 'Too many attempts. Wait a minute, then try again.',
  // What `pocketop web` says about a machine that it reaches for its page, which has words of its own.
  offline: 'The machine does not answer. Check that it is on and that Pocketop runs on it.',
  revoked: 'The machine does not know this browser any more. Add it again.',
  version:
    'This app and Pocketop on the machine do not speak the same version. Update both, then try again.',
  stranger:
    'The machine lets only paired devices in. Run “pocketop devices trust” on it to let your own devices look, or pair with “pocketop pair”.',
  ssh: 'SSH to the machine did not work.',
  sshLogin: 'SSH did not let you in: the password was wrong, no key was accepted, or the question was closed.',
  sshMissing: 'Pocketop is not installed on the machine that SSH reached. Install it there, then try again.',
  moved: 'This is the same machine as another one in the list, which now has this way too.',
  // The connection failed.
  certificate:
    'Something else answers at this address: its certificate is not the one from the pairing. If Pocketop was installed again on the machine, remove it here and pair again.',
  key: 'The key of this phone for this machine is gone. Remove the machine here and pair again.',
  protocol:
    'The answer was not from Pocketop, or from a version this app does not understand. Update both, then try again.',
  network:
    'The machine does not answer. Check that it is on, that Pocketop runs on it, and that this phone is in the same network or Tailscale.',
};

export function explain(reason: string): string {
  if (Object.hasOwn(REASONS, reason)) return REASONS[reason]!;
  return 'The machine refused the connection. Update Pocketop and this app, then try again.';
}

/** Trying again does not help until the user does something. */
export function isFinal(reason: string): boolean {
  const final = ['unknown', 'signature', 'version', 'key', 'revoked', 'stranger', 'sshLogin', 'sshMissing', 'moved'];
  return final.includes(reason) || !Object.hasOwn(REASONS, reason);
}
