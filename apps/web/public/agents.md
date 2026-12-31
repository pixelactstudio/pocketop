
## What happened on this machine
Pocketop records load, processes, services, alerts and restarts, and on Linux crashes and programs
killed for memory. When something on this machine is slow, broke, crashed, restarted or ran out of
memory, ask it first, before you guess:
- `pocketop why`: alerts, warnings of the last hour, and what is unusual now.
- `pocketop why --at 15:37` (or `--at "2026-12-29 15:37"`): what happened around that moment: crashes,
  starts and ends, errors in the log, load. Facts close in time, not causes. Start here when something broke.
- `echo '{"id":1,"request":{"type":"events","range":{"from":0,"to":9999999999999},"kinds":[],"limit":50}}' | pocketop api`
  lists the newest events. Times are Unix milliseconds.
- `pocketop api --help`: history, the processes of a past moment, usage and logs.
- `pocketop status`: whether it runs, and what it cannot measure here.
Only look with it. Do not end processes, restart services or change alerts unless you are asked to.
If `pocketop` is not found, say so, and point to https://pocketop.damnlabs.com/docs/install. Do not
install it without asking.
