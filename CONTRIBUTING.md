# Contributing

Bug reports, ideas and pull requests are welcome. Everybody here follows the
[code of conduct](CODE_OF_CONDUCT.md).

- **Something is broken?** Look at [When something is wrong](docs/troubleshooting.md), then
  [open an issue](https://github.com/pixelactstudio/pocketop/issues/new/choose).
- **A security problem?** [Report it in private](SECURITY.md).
- **An idea?** Open an issue before you write much code, so that we can agree on it first.

## Build and test

The [README](README.md#build) lists what you need and where everything is.
[How it works](docs/how-it-works.md) explains the parts of the agent. The
[website](apps/web/README.md) and the [Android app](apps/mobile/README.md) have a README of their own.

Run what belongs to your change. CI runs all of it, and the Rust tests on Linux and
Windows:

```sh
# Rust, in the directory of the workspace, such as apps/agent
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Everything else, at the top of the repository
pnpm install
pnpm lint
pnpm test
```

`node packaging/e2e.mjs apps/agent/target/debug/pocketop --foreground` tries most features in a
temporary directory. Without `--foreground` it only runs in CI, because it installs the agent and removes
it again with its history.

If you change a type that the agent sends or gets, in `apps/agent/crates/core`, run
`node packages/protocol/generate.mjs` and commit the result.

## Pull requests

- One change per pull request, with a test when it changes what the program does.
- The title follows [Conventional Commits](https://www.conventionalcommits.org), such as
  `fix: count swap only once`. It becomes the entry in the changelog, so write it for people who use
  Pocketop. `feat`, `fix`, `perf` and `refactor` lead to a release, `docs`, `test`, `ci` and `chore` do not.
- Say what you tested, and on which system.
- When something changes for people who use it, change its page in `docs` too.
- Something new in the Android app also goes into its **What is new**, with a picture if it matters. A check
  asks for it, and [AGENTS.md](AGENTS.md#the-android-app-says-what-is-new) says how.
- A new dependency needs a reason, and a licence that fits.

`cargo deny --manifest-path apps/agent/Cargo.toml check` tells whether the licence of a crate fits.

Your contribution is under the license of the project, [GPL-3.0-only](LICENSE). There is nothing else to
sign.
