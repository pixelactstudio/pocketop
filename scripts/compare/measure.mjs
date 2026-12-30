// Measures what system monitors cost on this machine, each in containers of its own.
//
//   node scripts/compare/measure.mjs <pocketop binary> [--rounds 2] [--only name,name] [--out file.json]
//
// Needs Linux with cgroup v2 and Docker. Every tool gets the processes and the network of the host,
// so it reads as much as it would outside a container. CPU time and memory are the kernel's own
// counters of the containers, so they include every program that a tool starts.
//
// Not counted, for any tool: what other programs do because of it. Such as systemd and the bus daemon
// when a tool asks for the services, the programs that a network meter puts into the kernel, and
// whatever draws the terminal.

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { cpus, release } from "node:os";
import { dirname, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    rounds: { type: "string", default: "2" },
    only: { type: "string" },
    out: { type: "string" },
    // Shorter times, to try the script. The numbers then mean nothing.
    quick: { type: "boolean", default: false },
  },
});
const binary = positionals[0] && resolve(positionals[0]);
if (!binary || !existsSync(binary)) {
  console.error("Usage: measure.mjs <pocketop binary> [--rounds 2] [--only name,name] [--out file]");
  process.exit(2);
}

// Seconds before the first reading, and between the first and the last one. A service has work that
// comes every few minutes, so it gets more time than a screen, which repeats within seconds.
const TIMES = options.quick
  ? { service: [15, 30], screen: [5, 15] }
  : { service: [180, 600], screen: [30, 120] };
const PREFIX = "pocketop-compare";
const IMAGE = PREFIX;

const docker = (...args) =>
  execFileSync("docker", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();

let started = [];
function run(name, args, image, command = []) {
  const container = `${PREFIX}-${name}`;
  started.push(container);
  return docker(
    "run",
    "-d",
    "--name",
    container,
    // The service needs root for its few rights, and the screens read what root may read.
    ...(image === IMAGE ? ["--user=root"] : []),
    // Docker would run the health check of an image inside it, and count that for the tool.
    "--no-healthcheck",
    "--log-opt",
    "max-size=1m",
    "--log-opt",
    "max-file=2",
    ...args,
    image,
    ...command,
  );
}

function stopAll() {
  for (const container of started) docker("rm", "-f", "-v", container);
  started = [];
}
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  process.on(signal, () => {
    stopAll();
    process.exit(130);
  });
}

const HOST = ["--pid=host", "--network=host"];
// The same rights for every tool that runs from the image here, so that each can read the same about
// the processes of others.
const ALL = [...HOST, "--cap-add=SYS_PTRACE", "--cap-add=DAC_READ_SEARCH"];
// What Pocketop needs from the host, apart from rights.
const PROGRAM = [
  // For the list of services. With the processes of the host, systemctl takes it for a chroot.
  "-v",
  "/run/systemd:/run/systemd:ro",
  "-v",
  "/run/dbus/system_bus_socket:/run/dbus/system_bus_socket",
  "-e",
  "SYSTEMD_IGNORE_CHROOT=1",
  "-v",
  `${binary}:/usr/local/bin/pocketop:ro`,
];
// What `pocketop install` gives the service on Linux, and nothing else.
const AGENT = [
  ...HOST,
  "--cap-drop=ALL",
  ...["BPF", "PERFMON", "DAC_READ_SEARCH", "SYS_PTRACE"].flatMap((right) => ["--cap-add", right]),
  ...PROGRAM,
];
const CONFIG =
  "printf '[telemetry]\\nusage = false\\ncrashes = false\\n[updates]\\ncheck = false\\n' > /tmp/config.toml";
// The first screen of version 0.2 does not list the processes, and every other tool here does. So it is
// also measured with them on it, which is the number to compare.
const LIST = `${CONFIG} && printf '[ui.overview]\\nleft = ["memory", "battery", "network", "disks", "gpu", "temperatures"]\\nright = ["processes"]\\n' >> /tmp/config.toml`;
const POCKETOP = [
  "-e",
  "POCKETOP_CONFIG=/tmp/config.toml",
  "-e",
  "POCKETOP_STATE=/tmp/state",
  "-e",
  "POCKETOP_SOCKET=/tmp/agent.sock",
];

/** A program on a terminal of 160 by 48 characters that nobody reads. */
function screen(name, command, args = ALL, before = "true") {
  const shell = `${before}; stty cols 160 rows 48; exec ${command}`;
  const terminal = ["-t", "-e", "TERM=xterm-256color", "-e", "LANG=C.UTF-8"];
  return [run(name, [...args, ...terminal], IMAGE, ["sh", "-c", shell])];
}

async function beszel() {
  const email = "compare@example.com";
  const password = "only-for-this-measurement";
  const hub = run(
    "beszel-hub",
    ["--network=host", "-e", `USER_EMAIL=${email}`, "-e", `USER_PASSWORD=${password}`],
    "henrygd/beszel:0.21.2",
    ["serve", "--http=127.0.0.1:8090"],
  );
  const api = async (path, body, token) => {
    const answer = await fetch(`http://127.0.0.1:8090${path}`, {
      method: body ? "POST" : "GET",
      headers: { "content-type": "application/json", ...(token && { authorization: token }) },
      body: body && JSON.stringify(body),
    });
    if (!answer.ok) throw new Error(`Beszel ${path}: ${answer.status} ${await answer.text()}`);
    return answer.json();
  };
  await sleep(5_000);
  const login = await api("/api/collections/users/auth-with-password", { identity: email, password });
  const { key } = await api("/api/beszel/getkey", null, login.token);
  const agent = run(
    "beszel-agent",
    [...HOST, "-e", "LISTEN=127.0.0.1:45876", "-e", `KEY=${key}`],
    "henrygd/beszel-agent:0.21.2",
  );
  await api(
    "/api/collections/systems/records",
    { name: "here", host: "127.0.0.1", port: "45876", users: [login.record.id] },
    login.token,
  );
  const check = async () => {
    const { items } = await api("/api/collections/system_stats/records", null, login.token);
    if (!items.length) throw new Error("The Beszel hub recorded nothing");
  };
  return { ids: [hub, agent], check };
}

/** A service that misses something does less work, so its numbers would be wrong. */
function working(container) {
  const status = docker("exec", container, "pocketop", "status");
  if (!/^agent +running/m.test(status) || /^problem/m.test(status)) {
    throw new Error(`Pocketop does not do all of its work:\n${status}`);
  }
}

/** Pocketop's screen without the service, so that it reads the machine itself. */
function ownScreen(name, config) {
  const ids = screen(name, "pocketop", [...ALL, ...PROGRAM, ...POCKETOP], config);
  // With a mistake in its file it would show something else.
  return { ids, check: () => docker("exec", `${PREFIX}-${name}`, "pocketop", "config", "check") };
}

// `every` is how often a tool reads the machine.
const TOOLS = [
  // In the background, keeping a history. At its default, and at the intervals of atop and Beszel.
  ...[
    ["pocketop-service", "10 s, processes 30 s", ""],
    ["pocketop-service-10s", "10 s", "[sampling]\\nprocesses = \"10s\"\\n"],
    ["pocketop-service-60s", "60 s", "[sampling]\\nsystem = \"60s\"\\nprocesses = \"60s\"\\n"],
    ["pocketop-service-600s", "600 s", "[sampling]\\nsystem = \"10m\"\\nprocesses = \"10m\"\\n"],
  ].map(([name, every, sampling]) => ({
    name,
    group: "service",
    every,
    start: () => {
      const config = `${CONFIG} && printf '${sampling}' >> /tmp/config.toml`;
      const command = ["sh", "-c", `${config}; exec pocketop agent`];
      const id = run(name, [...AGENT, ...POCKETOP], IMAGE, command);
      const container = `${PREFIX}-${name}`;
      const check = () => {
        docker("exec", container, "pocketop", "config", "check");
        working(container);
      };
      return { ids: [id], check };
    },
  })),
  {
    name: "netdata",
    group: "service",
    every: "1 s",
    start: () => {
      // As its documentation says, without the parts that reach the rest of the host.
      const id = run(
        "netdata",
        [
          ...HOST,
          "--cap-add=SYS_PTRACE",
          "--security-opt",
          "apparmor=unconfined",
          "-e",
          "DO_NOT_TRACK=1",
          ...["/proc", "/sys", "/etc/passwd", "/etc/group", "/etc/os-release"].flatMap((path) => [
            "-v",
            `${path}:/host${path}:ro`,
          ]),
        ],
        "netdata/netdata:v2.13.1",
        ["-W", "set", "web", "bind to", "127.0.0.1"],
      );
      const check = async () => {
        const answer = await fetch("http://127.0.0.1:19999/api/v1/data?chart=system.cpu&after=-60");
        if (!answer.ok) throw new Error(`Netdata recorded nothing: ${answer.status}`);
      };
      return { ids: [id], check };
    },
  },
  { name: "beszel", group: "service", every: "60 s", start: beszel },
  ...[
    ["atop-service", 600],
    ["atop-service-10s", 10],
  ].map(([name, seconds]) => ({
    name,
    group: "service",
    every: `${seconds} s`,
    start: () => {
      const command = ["atop", "-w", "/tmp/atop.raw", `${seconds}`];
      const id = run(name, ALL, IMAGE, command);
      const check = () => docker("exec", `${PREFIX}-${name}`, "test", "-s", "/tmp/atop.raw");
      return { ids: [id], check };
    },
  })),

  // On the screen, at the default of each and at one second for all.
  ...[
    ["pocketop", `pocketop`, "1 s"],
    ["btop", "btop", "2 s"],
    ["htop", "htop", "1.5 s"],
    ["bottom", "btm", "1 s"],
    ["glances", "/opt/glances/bin/glances", "2 s"],
    ["atop", "atop", "10 s"],
    ["btop-1s", "btop --update 1000", "1 s"],
    ["htop-1s", "htop --delay=10", "1 s"],
    ["glances-1s", "/opt/glances/bin/glances --time 1", "1 s"],
    ["atop-1s", "atop 1", "1 s"],
  ].map(([name, command, every]) => ({
    name,
    group: "screen",
    every,
    start: () => {
      if (name !== "pocketop") return { ids: screen(name, command) };
      return ownScreen(name, CONFIG);
    },
  })),
  { name: "pocketop-list", group: "screen", every: "1 s", start: () => ownScreen("pocketop-list", LIST) },
  // The service and its terminal interface together, as after installing.
  ...[
    ["pocketop-with-service", CONFIG],
    ["pocketop-list-with-service", LIST],
  ].map(([name, config]) => ({
    name,
    group: "screen",
    every: "1 s",
    start: () => {
      // Named, so that it does not ask the questions of the first start.
      const before = `${config}; (pocketop agent >/tmp/agent.log 2>&1 &); sleep 2`;
      const ids = screen(name, "pocketop --face default", [...AGENT, ...POCKETOP], before);
      return { ids, check: () => working(`${PREFIX}-${name}`) };
    },
  })),
];

/** The folder of the kernel's counters for a container, which depends on how Docker is set up. */
function counters(id) {
  const pid = docker("inspect", "-f", "{{.State.Pid}}", id);
  return `/sys/fs/cgroup${readFileSync(`/proc/${pid}/cgroup`, "utf8").trim().split("::")[1]}`;
}

function read(directory) {
  const file = (name) => readFileSync(`${directory}/${name}`, "utf8");
  const stat = (name) => Number(new RegExp(`^${name} (\\d+)`, "m").exec(file("memory.stat"))[1]);
  return {
    cpu: Number(/usage_usec (\d+)/.exec(file("cpu.stat"))[1]) / 1e6,
    // What only this tool uses: its own memory, shared memory and what went to swap.
    private: stat("anon") + stat("shmem") + Number(file("memory.swap.current")),
    // What the kernel holds for it, such as the tables of a network meter. Program files are left
    // out: who pays for one in memory depends on who read it first.
    kernel: stat("kernel"),
  };
}

const sum = (folders) =>
  folders.map(read).reduce((a, b) => ({
    cpu: a.cpu + b.cpu,
    private: a.private + b.private,
    kernel: a.kernel + b.kernel,
  }));

const median = (numbers) => {
  const sorted = numbers.toSorted((a, b) => a - b);
  const middle = sorted.length >> 1;
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};

async function measure(tool) {
  const [warmup, window] = TIMES[tool.group];
  try {
    const { ids, check } = await tool.start();
    const folders = ids.map(counters);
    await sleep(warmup * 1000);
    const at = new Date().toISOString();
    const start = { time: performance.now(), ...sum(folders) };
    const samples = [start];
    while (performance.now() - start.time < window * 1000) {
      await sleep(Math.min(5_000, window * 1000 - (performance.now() - start.time)));
      samples.push({ time: performance.now(), ...sum(folders) });
    }
    const end = samples.at(-1);
    for (const container of started) {
      if (docker("inspect", "-f", "{{.State.Running}}", container) !== "true") {
        throw new Error(`${container} ended:\n${docker("logs", "--tail", "30", container)}`);
      }
    }
    await check?.();
    const seconds = (end.time - start.time) / 1000;
    return {
      at,
      cpu: ((end.cpu - start.cpu) / seconds) * 100,
      private: median(samples.map((sample) => sample.private)),
      privateMax: Math.max(...samples.map((sample) => sample.private)),
      kernel: median(samples.map((sample) => sample.kernel)),
      seconds,
    };
  } finally {
    stopAll();
  }
}

const only = options.only?.split(",");
const tools = TOOLS.filter((tool) => !only || only.includes(tool.name));
const directory = dirname(fileURLToPath(import.meta.url));
execFileSync("docker", ["build", "-q", "-t", IMAGE, directory], { stdio: "inherit" });

const version = (command) =>
  docker("run", "--rm", "--user=root", "-v", `${binary}:/usr/local/bin/pocketop:ro`, IMAGE, "sh", "-c", command);
const machine = {
  date: new Date().toISOString().slice(0, 10),
  processor: `${cpus()[0].model.trim()}, ${cpus().length} threads`,
  kernel: release(),
  processes: Number(execFileSync("sh", ["-c", "ps -e --no-headers | wc -l"], { encoding: "utf8" })),
  versions: version(
    "pocketop --version; btop --version | head -1; htop --version; btm --version; " +
      "/opt/glances/bin/glances --version | head -1; atop -V | head -1 | cut -d' ' -f1-4",
  ).split("\n"),
};
console.log(machine);

const results = Object.fromEntries(tools.map((tool) => [tool.name, { every: tool.every, runs: [] }]));
const megabytes = (bytes) => (bytes / 2 ** 20).toFixed(1);
for (let round = 1; round <= Number(options.rounds); round++) {
  for (const tool of tools) {
    try {
      const run = await measure(tool);
      results[tool.name].runs.push(run);
      console.log(
        `${round} ${tool.name.padEnd(22)} ${run.cpu.toFixed(3).padStart(8)} % CPU ` +
          `${megabytes(run.private).padStart(7)} MB private ${megabytes(run.kernel).padStart(7)} MB in the kernel`,
      );
    } catch (error) {
      process.exitCode = 1;
      console.error(`${round} ${tool.name}: ${error.message}`);
    }
    if (options.out) writeFileSync(options.out, JSON.stringify({ machine, results }, null, 2));
  }
}
