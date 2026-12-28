// Temporary: what each part of the agent costs on Windows. All intervals ten times as often.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [binary] = process.argv.slice(2);
if (process.platform !== "win32") {
  console.log("Runs on Windows only.");
  process.exit(0);
}

const powershell = (script) =>
  execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();

const variants = {
  all: "",
  "no-temperatures": "[collectors]\ntemperatures = false\n",
  "no-gpus": "[collectors]\ngpus = false\n",
  "no-services": "[collectors]\nservices = false\n",
  "no-ports": "[collectors]\nports = false\n",
  "no-traffic": "[collectors]\ntraffic = false\n",
  "no-processes": "[collectors]\nprocesses = false\nservices = false\nports = false\ntraffic = false\n",
  "no-history": "[history]\nenabled = false\n",
  "all-again": "",
};

for (const [name, extra] of Object.entries(variants)) {
  const directory = mkdtempSync(join(tmpdir(), "pocketop-cost-"));
  writeFileSync(
    join(directory, "config.toml"),
    '[sampling]\nsystem = "1s"\nprocesses = "3s"\nwrite = "6s"\n[telemetry]\nusage = false\ncrashes = false\n' +
      `[updates]\ncheck = false\n[alerting]\npresets = false\n${extra}`,
  );
  const agent = spawn(resolve(binary), ["agent"], {
    stdio: ["ignore", "inherit", "inherit"],
    env: {
      ...process.env,
      POCKETOP_CONFIG: join(directory, "config.toml"),
      POCKETOP_STATE: join(directory, "state"),
      POCKETOP_SOCKET: `\\\\.\\pipe\\pocketop-cost-${name}`,
    },
  });
  const read = () =>
    powershell(
      `$p = Get-Process -Id ${agent.pid}; "$($p.TotalProcessorTime.TotalMilliseconds) $($p.PrivateMemorySize64) $($p.HandleCount) $($p.Threads.Count)"`,
    )
      .split(" ")
      .map(Number);
  await sleep(20_000);
  const [start] = read();
  const began = performance.now();
  await sleep(90_000);
  const [end, memory, handles, threads] = read();
  const seconds = (performance.now() - began) / 1000;
  console.log(
    `${name.padEnd(16)} ${(((end - start) / seconds) * 1000).toFixed(0).padStart(6)} us/s ` +
      `${(memory / 2 ** 20).toFixed(1)} MB ${handles} handles ${threads} threads`,
  );
  agent.kill();
  await sleep(2_000);
}
