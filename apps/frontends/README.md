# Ready-made frontends

Interfaces that people can use in the place of the one that is built in. What they are and how to get
them is in [docs/frontends.md](../../docs/frontends.md).

| Folder | |
|---|---|
| `kit` | What all share: the connection to `pocketop api`, its data, the archive with ranges and a date picker, processes as groups, tree and list, and the terminal. It knows nothing about looks |
| `demo` | An invented computer that speaks like `pocketop api`, for tests and pictures |
| the others | One frontend each, with its `frontend.toml` and a page about its idea and keys |

This is a workspace of its own, so that it neither slows down the build of the agent nor ends up in it.

```sh
cargo build -p demo -p panels
POCKETOP=target/debug/demo target/debug/panels   # an invented computer
POCKETOP=pocketop target/debug/panels            # yours
cargo test
```

`DEMO=quiet` is a small server, `DEMO=huge` has 128 cores, `DEMO_AGENT=no` has no agent, and
`DEMO_NASTY=yes` has names that try to give commands to the terminal. With `DEMO_BROKEN=alertRules,events`
these questions fail.

`packaging/frontends.sh` packs all of them. A new folder with a `frontend.toml` is in the download by
itself.
