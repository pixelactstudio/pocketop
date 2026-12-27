# Security

## Report a vulnerability

Please report it in private, not in an issue:
**[Report a vulnerability](https://github.com/pixelactstudio/pocketop/security/advisories/new)**.
Without a GitHub account, write to [hello@pixelactstudio.com](mailto:hello@pixelactstudio.com).

What helps:

- The version, from `pocketop --version` or the settings of the app, and the system
- What an attacker can do, and what they need for it, such as an account on the machine or a paired
  device
- The steps to see it happen

You get an answer within a week. Once a fix is released, the problem is published as an advisory, with
your name if you like. Please keep it to yourself until then.

## Which versions get fixes

The latest release, and the nightly build. Older releases do not.

## What counts

[Who may do what](docs/security.md) describes the borders that Pocketop promises to keep. Anything that
crosses one counts, for example:

- A device that is not paired gets data, or a paired one does more than it is permitted to
- Somebody uses the agent who is neither an administrator nor the user who installed it
- Somebody who is no administrator gets the rights of the agent or the helper
- Passwords that Pocketop recognizes end up in the history, although `commands` is not `"full"`
- Install scripts, packages or downloads that can be replaced by somebody else

These do not count: what an administrator of the machine can do, and passwords in a form that Pocketop
does not recognize. For the second one, an issue is fine, without the real password in it.
