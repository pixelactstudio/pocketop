// Installs the agent on this machine, uses everything once, and removes it again. Only for
// machines that are thrown away afterwards, such as in CI.
//
//   node packaging/e2e.mjs <pocketop binary>
//
// With --foreground it installs nothing. It starts the agent in a temporary directory, and
// leaves out what needs a service or the helper. This part is safe everywhere.

import { spawn, spawnSync } from "node:child_process";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { existsSync, mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { connect as connectTls } from "node:tls";

const windows = process.platform === "win32";
const foreground = process.argv.includes("--foreground");
const built = process.argv.slice(2).find((argument) => !argument.startsWith("--"));
if (!built) throw new Error("Usage: e2e.mjs <pocketop binary> [--foreground]");

// Devices check the fingerprint of the certificate instead. This script does so below.
process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";
process.removeAllListeners("warning");

let paths = windows
  ? {
      program: "C:\\Program Files\\pocketop\\pocketop.exe",
      config: "C:\\ProgramData\\pocketop\\config.toml",
      state: "C:\\ProgramData\\pocketop\\state",
      socket: "\\\\.\\pipe\\pocketop",
    }
  : {
      program: "/usr/local/bin/pocketop",
      config: "/etc/pocketop/config.toml",
      state: "/var/lib/pocketop",
      socket: "/run/pocketop/pocketop.sock",
    };
let temporary;
if (foreground) {
  temporary = mkdtempSync(join(tmpdir(), "pocketop-e2e-"));
  paths = {
    program: resolve(built),
    config: join(temporary, "config.toml"),
    state: join(temporary, "state"),
    socket: windows ? `\\\\.\\pipe\\pocketop-e2e-${process.pid}` : join(temporary, "agent.sock"),
  };
  process.env.POCKETOP_CONFIG = paths.config;
  process.env.POCKETOP_STATE = paths.state;
  process.env.POCKETOP_SOCKET = paths.socket;
}

// ---- Tools -----------------------------------------------------------------------------------

function step(text) {
  console.log(`\n== ${text}`);
}

function check(what, holds, details = "") {
  if (!holds) throw new Error(`${what}: no. ${details}`);
  console.log(`   ${what}: yes`);
}

function run(program, args, options = {}) {
  const result = spawnSync(program, args, { encoding: "utf8", ...options });
  if (result.error) throw result.error;
  return { ...result, text: `${result.stdout ?? ""}${result.stderr ?? ""}`.trim() };
}

/** With full rights. The Windows machines of CI have them anyway. */
const asRoot = (program, args, options) =>
  windows || foreground ? run(program, args, options) : run("sudo", [program, ...args], options);

function succeeds(result) {
  if (result.status !== 0) throw new Error(`failed with ${result.status}: ${result.text}`);
  return result.stdout.trim();
}

const pocketop = (...args) => run(paths.program, args);
const pocketopAsRoot = (...args) => asRoot(paths.program, args);

/** Without blocking this program, which may have to answer meanwhile. */
function pocketopMeanwhile(...args) {
  const command = spawn(paths.program, args);
  let text = "";
  for (const stream of [command.stdout, command.stderr]) {
    stream.setEncoding("utf8").on("data", (part) => (text += part));
  }
  const ended = new Promise((done) => command.on("close", done));
  return { ended, text: () => text };
}

async function until(what, find, seconds = 30) {
  const end = Date.now() + seconds * 1000;
  let last;
  while (Date.now() < end) {
    try {
      const found = await find();
      if (found) {
        console.log(`   ${what}: yes`);
        return found;
      }
      last = `last answer: ${JSON.stringify(found)}`;
    } catch (error) {
      last = error.message;
    }
    await sleep(500);
  }
  throw new Error(`${what}: not after ${seconds} seconds. ${last}`);
}

function writeConfig(text) {
  if (windows || foreground) writeFileSync(paths.config, text);
  // Keeps the owner and the mode.
  else succeeds(run("sudo", ["tee", paths.config], { input: text }));
}

/** One request, the way the terminal interface sends it. */
function ask(request, wanted = "reply") {
  return new Promise((done, fail) => {
    const connection = connect(paths.socket, () => {
      connection.write(`${JSON.stringify({ id: 1, request })}\n`);
    });
    connection.setTimeout(20_000, () => connection.destroy(new Error("no answer")));
    connection.setEncoding("utf8");
    connection.on("error", fail);
    connection.on("close", () => fail(new Error("closed")));
    let text = "";
    connection.on("data", (part) => {
      text += part;
      const lines = text.split("\n");
      text = lines.pop();
      for (const line of lines) {
        const message = JSON.parse(line);
        if (message.type === "reply" && message.reply.type === "failed") {
          fail(new Error(message.reply.value));
        } else if (message.type === wanted) {
          done(wanted === "reply" ? message.reply.value : message[wanted]);
        } else {
          continue;
        }
        connection.destroy();
      }
    });
  });
}

const watch = (needs) => ask({ type: "watch", needs }, "update");
const recently = () => ({ from: Date.now() - 600_000, to: Date.now() + 1000 });

/** A paired device, as described in docs/protocol.md. */
class Device {
  #keys = generateKeyPairSync("ec", { namedCurve: "P-256" });
  #waiting = new Map();
  #calls = 0;

  constructor(link) {
    const parts = new URL(link).searchParams;
    this.host = parts.get("h");
    this.code = parts.get("c");
    this.fingerprint = Buffer.from(parts.get("f"), "base64url");
  }

  async certificateMatches() {
    const [host, port] = this.host.split(/:(?=\d+$)/);
    const certificate = await new Promise((done, fail) => {
      const socket = connectTls({ host, port: Number(port), rejectUnauthorized: false }, () => {
        done(socket.getPeerCertificate().raw);
        socket.destroy();
      });
      socket.on("error", fail);
    });
    return createHash("sha256").update(certificate).digest().equals(this.fingerprint);
  }

  /** Pairs the first time, and says hello after that. Resolves to the answer of the agent. */
  connect() {
    return new Promise((done, fail) => {
      this.socket = new WebSocket(`wss://${this.host}/v1`);
      this.socket.onerror = () => fail(new Error("the connection failed"));
      this.socket.onmessage = ({ data }) => {
        const message = JSON.parse(data);
        if (message.type === "challenge") {
          this.socket.send(JSON.stringify(this.#prove(Buffer.from(message.nonce, "base64url"))));
        } else if (message.type === "welcome" || message.type === "denied") {
          this.id ??= message.device;
          done(message);
        } else if (message.type === "reply") {
          this.#waiting.get(message.id)?.(message.reply);
        }
      };
      this.closed = new Promise((closed) => (this.socket.onclose = closed));
    });
  }

  #prove(nonce) {
    const type = this.id ? "hello" : "pair";
    const text = Buffer.from(`pocketop-v1\0${type}\0`);
    const bytes = Buffer.concat([text, nonce, this.fingerprint]);
    const signature = sign("sha256", bytes, this.#keys.privateKey).toString("base64url");
    if (this.id) return { type, device: this.id, signature };
    const { x, y } = this.#keys.publicKey.export({ format: "jwk" });
    const point = [Buffer.from([4]), Buffer.from(x, "base64url"), Buffer.from(y, "base64url")];
    const publicKey = Buffer.concat(point).toString("base64url");
    return { type, code: this.code, publicKey, name: "End to end", signature };
  }

  call(request) {
    const id = ++this.#calls;
    this.socket.send(JSON.stringify({ id, request }));
    return new Promise((done, fail) => {
      this.#waiting.set(id, done);
      this.closed.then(() => fail(new Error(`closed instead of an answer to ${request.type}`)));
    });
  }
}

/** Runs `pocketop pair` and lets a device use the code. */
async function pair(...options) {
  const command = pocketopMeanwhile("pair", ...options);
  const link = await until("pair shows a link", () => command.text().match(/pocketop:\/\/\S+/)?.[0]);
  const device = new Device(link);
  check("the certificate has the fingerprint of the link", await device.certificateMatches());
  const answer = await device.connect();
  check("the device is welcome", answer.type === "welcome", JSON.stringify(answer));
  check("pair notices it", (await command.ended) === 0, command.text());

  const second = new Device(link);
  const denied = await second.connect();
  check("the code works only once", denied.reason === "code", JSON.stringify(denied));
  return device;
}

// ---- What is tested ----------------------------------------------------------------------------

function install() {
  step("Install");
  console.log(succeeds(asRoot(resolve(built), ["install"])));
  if (windows) return;
  const owner = (path, format) => succeeds(run("sudo", ["stat", "-c", format, path]));
  const me = succeeds(run("id", ["-un"]));
  const socket = owner(paths.socket, "%U %a");
  check("only this user can open the socket", socket === `${me} 600`, socket);
  const config = owner(paths.config, "%U:%G %a");
  check("only the agent can read the config", config === "root:pocketop 640", config);
  const state = owner(paths.state, "%U %a");
  check("only the agent can read the history", state === "pocketop 700", state);
  succeeds(run("systemd-analyze", ["verify", "--man=no", "pocketop.service"]));
  const stranger = run("sudo", ["-u", "nobody", paths.program, "status"]);
  check("other users are kept out", stranger.status === 1, stranger.text);
  check("and are told why", stranger.text.includes("user who installed"), stranger.text);
}

async function useIt() {
  step("Status");
  const status = JSON.parse(succeeds(pocketop("status", "--json")));
  console.log(succeeds(pocketop("status")));
  if (!foreground) {
    check("the agent misses nothing", status.problems.length === 0, status.problems.join("\n"));
  }

  step("Change the config while the agent runs");
  const received = [];
  const listener = createServer((request, response) => {
    let body = "";
    request.on("data", (part) => (body += part));
    request.on("end", () => {
      received.push({ body, key: request.headers["x-key"] });
      response.end();
    });
  });
  await new Promise((done) => listener.listen(0, "127.0.0.1", done));
  const config = `
[sampling]
system = "1s"
processes = "1s"
write = "1s"

[remote]
enabled = true
interface = "${foreground ? "lo" : "lan"}"

[receivers.local]
type = "webhook"
url = "http://127.0.0.1:${listener.address().port}/"
headers = { X-Key = "secret" }
body = 'Test: {message}'
`;
  writeConfig(config);
  succeeds(pocketopAsRoot("config", "check"));
  await until("remote access is on", async () => (await ask({ type: "status" })).address);

  step("Alerts");
  console.log(succeeds(pocketop("alerts", "list")));
  const test = pocketopMeanwhile("alerts", "test", "local");
  check("a test message is sent", (await test.ended) === 0, test.text());
  const [message] = received;
  check("the receiver got the message", message?.body.startsWith("Test: "), JSON.stringify(received));
  check("with the header", message.key === "secret");
  check("an unknown receiver fails", pocketop("alerts", "test", "nobody").status === 1);
  listener.close();

  step("A mistake in the config");
  writeConfig(`${config}\n[history]\nraw = "soon"\n`);
  const mistake = pocketopAsRoot("config", "check");
  check("config check finds it", mistake.status === 1 && mistake.text.includes("soon"), mistake.text);
  await until("the agent reports it", async () => (await ask({ type: "status" })).problems.length);
  writeConfig(config);
  await until("and recovers", async () => {
    const { problems } = await ask({ type: "status" });
    return !problems.some((problem) => problem.includes("config"));
  });

  await records();
  terminal();
  await devices();
}

async function records() {
  step("What the agent sees and records");
  const root = windows ? "C:\\" : "/";
  const now = await watch({ disks: true, processes: true, services: true, ports: true });
  if (!foreground || !windows) {
    // The mounts of the service are read-only, which must not hide them.
    check("the system disk", now.disks.some((disk) => disk.mount === root), JSON.stringify(now.disks));
  }
  check("processes", now.processes.changed.length > 10);
  check("services", now.services.length > 10);

  if (!foreground) {
    // Needs the right to look into processes of other users.
    const known = now.ports.some(({ port, pid }) => port < 1024 && pid !== null);
    check("the process behind a port of the system", known, JSON.stringify(now.ports));
    const writer = `setInterval(() => fs.writeFileSync(${JSON.stringify(
      join(windows ? tmpdir() : "/root", "pocketop-e2e"),
    )}, Buffer.alloc(4 << 20)), 200)`;
    const args = [process.execPath, "-e", writer];
    const other = windows ? spawn(args[0], args.slice(1)) : spawn("sudo", args);
    await until("the disk use of another user", async () => {
      const by = windows ? "app" : "user";
      const totals = await ask({ type: "usage", range: recently(), by });
      const wanted = windows ? /^node/i : /^root$/;
      return totals.some((total) => wanted.test(total.name) && total.writtenBytes > 1 << 20);
    });
    // sudo passes this on.
    other.kill();

    await until("network use per process", async () => {
      await (await fetch("https://api.github.com/zen")).text();
      const totals = await ask({ type: "usage", range: recently(), by: "app" });
      return totals.some((total) => /^node/i.test(total.name) && total.downBytes > 0);
    });
  }
  await until("history", async () => {
    const metrics = ["cpu.used_percent", "disk.used_percent"];
    const query = { range: recently(), points: 100, metrics };
    const series = await ask({ type: "history", query });
    return metrics.every((metric) => series.some((s) => s.metric === metric && s.points.length > 1));
  });
}

/** The test opens the interface in a real terminal, and finds the agent by itself. */
function terminal() {
  step("Terminal interface");
  const args = ["test", "--locked", "-p", "pocketop", "--test", "terminal", "--", "--nocapture"];
  const cwd = new URL("../apps/agent/", import.meta.url);
  const result = run("cargo", args, { cwd });
  console.log(result.text);
  check("it works", result.status === 0);
  check("it uses the agent", result.text.includes("● agent"));
}

async function devices() {
  step("A paired device");
  if (!foreground) {
    console.log(succeeds(asRoot(resolve(built), ["install", "--helper"])));
    if (!windows) succeeds(run("systemd-analyze", ["verify", "--man=no", "pocketop-helper.service"]));
    await until("the agent is back", async () => (await ask({ type: "status" })).address);
  }
  const route = foreground ? [] : ["--lan"];
  const device = await pair(...route, "--allow-kill", "--allow-services");
  check("it is in the list", succeeds(pocketop("devices", "list")).includes(device.id));
  const status = await device.call({ type: "status" });
  check("it sees the status", status.type === "status", JSON.stringify(status));
  const forbidden = await device.call({ type: "devices" });
  check("it cannot manage devices", forbidden.type === "denied", JSON.stringify(forbidden));

  if (foreground) await allow(device);
  else await actions(device);

  succeeds(pocketop("devices", "revoke", device.id));
  await device.closed;
  const again = await device.connect();
  check("a revoked device is refused", again.reason === "unknown", JSON.stringify(again));
}

/** The agent ends the connection, and tells the device its new permissions when it comes back. */
async function allow(device, ...permissions) {
  succeeds(pocketop("devices", "allow", device.id, ...permissions));
  await device.closed;
  const { permissions: now } = await device.connect();
  const expected = permissions.includes("--kill") && permissions.includes("--services");
  check(`permissions${permissions.map((name) => ` ${name}`).join("") || " none"}`,
    now.kill === expected && now.services === expected, JSON.stringify(now));
}

async function actions(device) {
  step("Actions through the helper");
  const find = async (needs, wanted) => {
    const update = await watch(needs);
    return (update.services ?? update.processes.changed).find(wanted);
  };
  let service = "e2e-target.service";
  if (windows) {
    const candidates = ["Spooler", "W32Time", "Themes"];
    const { name } = await find(
      { services: true },
      ({ name, state }) => candidates.includes(name) && state === "running",
    );
    service = name;
  } else {
    succeeds(run("sudo", ["systemd-run", "--quiet", "--unit", "e2e-target", "sleep", "9999"]));
  }
  const running = () =>
    find({ services: true }, ({ name, pid }) => name === service && pid !== null);

  const before = await until(`${service} runs`, running);
  await allow(device);
  const restart = { type: "restartService", name: service };
  check("nothing without permission", (await device.call(restart)).type === "denied");
  await allow(device, "--kill", "--services");
  const restarted = await device.call(restart);
  check("it restarts a service", restarted.type === "done", JSON.stringify(restarted));
  const after = await until("the service has a new process", async () => {
    const found = await running();
    return found && found.pid !== before.pid && found;
  });

  let { pid } = after;
  let own;
  if (windows) {
    own = spawn("ping", ["-n", "9999", "127.0.0.1"]);
    ({ pid } = own);
  }
  const process_ = await until("the process is there", () =>
    find({ processes: true }, (process) => process.pid === pid),
  );
  const kill = { type: "kill", pid, started: process_.started };
  const wrong = await device.call({ ...kill, started: kill.started - 100 });
  check("a PID that was used again is left alone", wrong.type === "failed", JSON.stringify(wrong));
  const killed = await device.call(kill);
  check("it ends a process", killed.type === "done", JSON.stringify(killed));
  await until("the process is gone", async () => {
    const found = await find({ processes: true }, (process) => process.pid === pid);
    return !found;
  });
}

async function stopAndStart() {
  step("Stop and start");
  succeeds(pocketopAsRoot("stop"));
  const stopped = pocketop("status");
  check("status says so", stopped.status === 1 && stopped.text.includes("not running"), stopped.text);
  succeeds(pocketopAsRoot("start"));
  const { oldest, started } = await until("it is back", () => ask({ type: "status" }));
  check("the history survived", oldest !== null && oldest < started, `${oldest} ${started}`);
}

function uninstall() {
  const exists = (path) => run("sudo", ["test", "-e", path]).status === 0;
  const there = windows ? existsSync : exists;
  const service = (name) =>
    windows
      ? run("sc.exe", ["query", name]).status === 0
      : ["service", "socket"].some((kind) => there(`/etc/systemd/system/${name}.${kind}`));
  const gone = () => {
    for (const name of ["pocketop", "pocketop-helper"]) check(`no service ${name}`, !service(name));
    const places = windows
      ? ["C:\\Program Files\\pocketop"]
      : [paths.program, "/run/pocketop", "/run/pocketop-helper"];
    for (const place of places) check(`no ${place}`, !there(place));
  };

  step("Uninstall");
  console.log(succeeds(asRoot(resolve(built), ["uninstall"])));
  gone();
  check("config and history are still there", there(paths.config) && there(paths.state));

  step("Uninstall and delete the records");
  const refused = asRoot(resolve(built), ["uninstall", "--purge"], { input: "no\n" });
  check("it asks first", refused.status === 1 && there(paths.config), refused.text);
  succeeds(asRoot(resolve(built), ["uninstall", "--purge"], { input: "yes\n" }));
  gone();
  check("no records", !there(paths.config) && !there(paths.state));
  if (!windows) check("no user", run("id", ["pocketop"]).status !== 0);
}

if (foreground) {
  const agent = spawn(paths.program, ["agent"], { stdio: ["ignore", "inherit", "inherit"] });
  const ended = new Promise((done) => agent.on("exit", done));
  try {
    await until("the agent runs", () => ask({ type: "status" }));
    if (!windows) {
      check("only this user can open the socket", (statSync(paths.socket).mode & 0o077) === 0);
    }
    await useIt();
  } finally {
    agent.kill();
    await ended;
    rmSync(temporary, { recursive: true, force: true });
  }
} else {
  if (process.env.CI !== "true") {
    throw new Error("This changes the system. Run it with --foreground, or in CI.");
  }
  try {
    install();
    await useIt();
    await stopAndStart();
    uninstall();
  } catch (error) {
    const log = windows
      ? run("cmd", ["/c", "type", join(paths.state, "agent.log")])
      : run("sudo", ["journalctl", "--no-pager", "-n", "100", "-u", "pocketop*"]);
    console.error(`\nLog of the agent:\n${log.text}`);
    throw error;
  }
}
console.log("\nEverything works.");
process.exit(0);
