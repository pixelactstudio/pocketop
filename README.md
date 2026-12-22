# Pocketop

A system monitor for Linux and Windows, written in Rust. One binary, no accounts, no cloud, no
telemetry.

Early development. Today it has a terminal interface with two screens:

- **Overview:** CPU per core, memory, disks, network, GPU, temperatures, battery
- **Processes:** tree, sorting, filter, mouse

macOS builds, but gets best-effort support only.

## Run

Needs Rust 1.95 or newer.

```sh
cd apps/agent
cargo run --release
```

## What each system reports

| | Linux | Windows | macOS |
|---|---|---|---|
| GPU usage and memory | NVIDIA, AMD | all vendors | yes, no total memory |
| GPU temperature and power | NVIDIA, AMD | NVIDIA | no |
| Temperatures | yes | rarely shared by the system | yes |
| Battery | yes | yes | no |

On Linux, a sleeping GPU is shown as asleep and not read, because reading would wake it.

## Develop

Needs Node 24 and pnpm as well.

```sh
pnpm install
pnpm lint
pnpm test
pnpm build
```

## License

[GPL-3.0](LICENSE)
