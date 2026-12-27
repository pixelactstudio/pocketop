// Temporary: does the number of open handles of the agent grow on Windows, and which handles?
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [binary] = process.argv.slice(2);
if (process.platform !== "win32") {
  console.log("The soak runs on Windows only.");
  process.exit(0);
}

const directory = mkdtempSync(join(tmpdir(), "pocketop-soak-"));
writeFileSync(
  join(directory, "config.toml"),
  '[sampling]\nsystem = "1s"\nprocesses = "1s"\nwrite = "1s"\n[telemetry]\nusage = false\ncrashes = false\n[updates]\ncheck = false\n',
);
const env = {
  ...process.env,
  POCKETOP_CONFIG: join(directory, "config.toml"),
  POCKETOP_STATE: join(directory, "state"),
  POCKETOP_SOCKET: `\\\\.\\pipe\\pocketop-soak-${process.pid}`,
};
const agent = spawn(resolve(binary), ["agent"], { stdio: ["ignore", "inherit", "inherit"], env });

const powershell = (script) =>
  execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();

const handleTool = join(directory, "handle64.exe");
try {
  powershell(`Invoke-WebRequest -UseBasicParsing https://live.sysinternals.com/handle64.exe -OutFile '${handleTool}'`);
} catch (error) {
  console.log(`No handle tool: ${error.message}`);
}
const kinds = () => {
  if (!existsSync(handleTool)) return;
  try {
    console.log(execFileSync(handleTool, ["-accepteula", "-nobanner", "-s", "-p", String(agent.pid)], { encoding: "utf8" }));
  } catch (error) {
    console.log(`handle failed: ${error.message}`);
  }
};

const started = Date.now();
async function watch(phase, seconds) {
  for (let passed = 0; passed < seconds; passed += 15) {
    await sleep(15_000);
    const line = powershell(
      `$p = Get-Process -Id ${agent.pid}; "$($p.HandleCount) handles, $($p.Threads.Count) threads, ` +
        `$([math]::Round($p.PrivateMemorySize64 / 1MB, 1)) MB private, $((Get-Process).Count) processes, ` +
        `$([math]::Round($p.TotalProcessorTime.TotalMilliseconds)) ms CPU"`,
    );
    console.log(`${phase} +${Math.round((Date.now() - started) / 1000)}s ${line}`);
  }
  kinds();
}

await watch("idle", 240);

const client = spawn(resolve(binary), ["api"], { stdio: ["pipe", "ignore", "inherit"], env });
const needs = Object.fromEntries(
  "cpu memory disks networks temperatures batteries gpus processes services containers ports fans"
    .split(" ")
    .map((part) => [part, true]),
);
client.stdin.write(`${JSON.stringify({ id: 1, request: { type: "watch", needs } })}\n`);
await watch("watched", 180);
client.kill();

// Programs that come and go.
const churn = spawn(
  "powershell",
  ["-NoProfile", "-Command", "while ($true) { cmd /c exit; Start-Sleep -Milliseconds 100 }"],
  { stdio: "ignore" },
);
await watch("churn", 120);
churn.kill();
await watch("calm", 60);

agent.kill();
process.exit(0);
