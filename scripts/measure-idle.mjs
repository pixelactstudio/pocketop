// Measures what the agent costs while nobody is connected, and fails when that is too much.
//
//   node scripts/measure-idle.mjs apps/agent/target/release/pocketop [cpu percent] [memory MB]

import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [binary, maxCpu = "0.5", maxMemory = "20"] = process.argv.slice(2);
const limits = { cpu: Number(maxCpu), memory: Number(maxMemory) };
if (!binary || !(limits.cpu > 0) || !(limits.memory > 0)) {
  console.error("Usage: measure-idle.mjs <pocketop binary> [cpu percent] [memory MB]");
  process.exit(2);
}

// The agent runs with its default settings, so nothing has to be extrapolated. Any minute that
// starts between two readings holds the same work: six readings of the system, two of the
// processes, services and ports, and one write to the database.
const SETTLE = 5_000;
const PERIOD = 60_000;

const directory = mkdtempSync(join(tmpdir(), "pocketop-idle-"));
const socket =
  process.platform === "win32"
    ? `\\\\.\\pipe\\pocketop-idle-${process.pid}`
    : join(directory, "agent.sock");
const agent = spawn(resolve(binary), ["agent"], {
  stdio: ["ignore", "inherit", "inherit"],
  env: {
    ...process.env,
    POCKETOP_CONFIG: join(directory, "config.toml"),
    POCKETOP_STATE: join(directory, "state"),
    POCKETOP_SOCKET: socket,
  },
});
const ended = new Promise((done) => {
  agent.on("error", (error) => done(`could not start: ${error.message}`));
  agent.on("exit", (code, signal) => done(`ended with ${code ?? signal}`));
});

try {
  await Promise.race([measure(), ended.then((why) => Promise.reject(new Error(`agent ${why}`)))]);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
} finally {
  agent.kill();
  await ended;
  rmSync(directory, { recursive: true, force: true, maxRetries: 5 });
}

async function measure() {
  await sleep(SETTLE);
  const start = { time: performance.now(), ...read() };
  let end = start;
  let highest = start;
  // On Windows and macOS each look starts a program, so there are fewer of them.
  const pause = process.platform === "linux" ? 1_000 : 10_000;
  while (end.time - start.time < PERIOD) {
    await sleep(Math.min(pause, PERIOD - (end.time - start.time)));
    end = { time: performance.now(), ...read() };
    highest = {
      private: Math.max(highest.private, end.private),
      resident: Math.max(highest.resident, end.resident),
    };
  }

  const seconds = (end.time - start.time) / 1000;
  const cpu = ((end.cpu - start.cpu) / seconds) * 100;
  const status = await ask({ type: "status" });
  for (const problem of status.problems) console.log(`Not included: ${problem}`);
  if (!status.oldest) throw new Error("The agent recorded nothing, so the numbers mean nothing.");

  const row = (name, value, limit) =>
    console.log(`${name.padEnd(16)} ${value.padStart(9)}   ${limit ? `limit ${limit}` : ""}`);
  console.log(`One minute with the default intervals, nothing extrapolated (${seconds.toFixed(1)} s):`);
  row("CPU", `${cpu.toFixed(3)} %`, `${limits.cpu} % of one core`);
  row("Private memory", megabytes(highest.private), `${limits.memory} MB`);
  row("Resident memory", megabytes(highest.resident), "");
  console.log("Memory is the highest value seen. Resident memory includes the program file itself.");
  if (cpu > limits.cpu || highest.private > limits.memory * 2 ** 20) {
    throw new Error("The agent uses too much.");
  }
}

function megabytes(bytes) {
  return `${(bytes / 2 ** 20).toFixed(1)} MB`;
}

/** Seconds of CPU time so far, and bytes of memory. */
function read() {
  const { pid } = agent;
  if (process.platform === "linux") {
    // The name of the program is in brackets and can hold spaces.
    const stat = readFileSync(`/proc/${pid}/stat`, "utf8").replace(/^.*\) /s, "").split(" ");
    // User and system time, of the agent and of the programs it ran, in hundredths of a second.
    const ticks = stat.slice(11, 15).reduce((sum, part) => sum + Number(part), 0);
    const status = readFileSync(`/proc/${pid}/status`, "utf8");
    const kilobytes = (name) => Number(status.match(new RegExp(`^${name}:\\s+(\\d+)`, "m"))[1]);
    return {
      cpu: ticks / 100,
      private: (kilobytes("RssAnon") + kilobytes("VmSwap")) * 1024,
      resident: kilobytes("VmRSS") * 1024,
    };
  }
  if (process.platform === "win32") {
    const script =
      `$p = Get-Process -Id ${pid}; ` +
      `"$($p.TotalProcessorTime.Ticks) $($p.PrivateMemorySize64) $($p.WorkingSet64)"`;
    const output = execFileSync("powershell", ["-NoProfile", "-Command", script], {
      encoding: "utf8",
    });
    const [ticks, private_, resident] = output.trim().split(" ").map(Number);
    return { cpu: ticks / 1e7, private: private_, resident };
  }
  // Without special rights, macOS shows only the resident memory.
  const [time, kilobytes] = execFileSync("ps", ["-o", "cputime=,rss=", "-p", String(pid)], {
    encoding: "utf8",
  })
    .trim()
    .split(/\s+/);
  const cpu = time.split(":").reduce((sum, part) => sum * 60 + Number(part), 0);
  const resident = Number(kilobytes) * 1024;
  return { cpu, private: resident, resident };
}

/** Sends one request the way the terminal interface does. */
function ask(request) {
  return new Promise((done, fail) => {
    const connection = connect(socket, () => {
      connection.write(`${JSON.stringify({ id: 1, request })}\n`);
    });
    let text = "";
    connection.setEncoding("utf8");
    connection.on("error", fail);
    connection.on("data", (part) => {
      text += part;
      if (!text.includes("\n")) return;
      connection.destroy();
      done(JSON.parse(text.split("\n")[0]).reply.value);
    });
  });
}
