// Installs the agent on this machine, uses everything once, and removes it again. Only for
// machines that are thrown away afterwards, such as in CI.
//
//   node packaging/e2e.mjs <pocketop binary>
//
// With --foreground it installs nothing. It starts the agent in a temporary directory, and
// leaves out what needs a service or the helper. This part is safe everywhere.

import { spawn, spawnSync } from "node:child_process";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { connect } from "node:net";
import { hostname, tmpdir } from "node:os";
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
  // A test is no usage.
  process.env.POCKETOP_INGEST = "";
}

// ---- Tools -----------------------------------------------------------------------------------

/** What did not work. The script goes on, so that one run shows everything that is wrong. */
const failures = [];

function failed(text) {
  failures.push(text);
  console.log(`   FAILED ${text}`);
}

/** One part of the test. Returns whether it came to its end. */
async function part(title, work) {
  console.log(`\n== ${title}`);
  try {
    await work();
    return true;
  } catch (error) {
    failed(`${title}: ${error.message}`);
    return false;
  }
}

function check(what, holds, details = "") {
  if (holds) console.log(`   ${what}: yes`);
  else failed(`${what}: no. ${details}`);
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
function meanwhile(program, ...args) {
  const command = spawn(program, args);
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
  // Only an administrator may give rights.
  const sudo = windows || options.every((option) => !option.startsWith("--allow")) ? [] : ["sudo"];
  const command = meanwhile(...sudo, paths.program, "pair", ...options);
  const link = await until("pair shows a link", () => {
    const found = command.text().match(/pocketop:\/\/\S+/);
    if (!found) throw new Error(command.text());
    return found[0];
  });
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

/** Of the whole system, with the type and as it is stored. */
const searchPath = () => {
  const key = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";
  return succeeds(run("reg.exe", ["query", key, "/v", "Path"]));
};
const searchPathBefore = windows ? searchPath() : "";

function install() {
  console.log(succeeds(asRoot(resolve(built), ["install"])));
  if (windows) {
    const now = searchPath();
    const short = run("C:\\Program Files\\pocketop\\pkt.exe", ["--version"]);
    check("pkt is short for it", short.status === 0, short.text);
    const there = now.startsWith(searchPathBefore) && now.endsWith("C:\\Program Files\\pocketop");
    return check("it is in the search path", there, now);
  }
  const short = succeeds(run("readlink", ["/usr/local/bin/pkt"]));
  check("pkt is short for it", short === paths.program, short);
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

async function status() {
  console.log(succeeds(pocketop("status")));
  const { problems } = JSON.parse(succeeds(pocketop("status", "--json")));
  if (!foreground) check("the agent misses nothing", problems.length === 0, problems.join("\n"));
}

/** Only that it can be seen and turned off. Tests of the agent check what is sent. */
async function telemetry() {
  const shown = JSON.parse(run(paths.program, ["telemetry", "show"]).stdout);
  const day = shown.events.find(({ event }) => event === "service day");
  check("it shows what would be sent", day?.properties.version && day.properties.cores > 0, JSON.stringify(shown));
  const text = JSON.stringify(shown).toLowerCase();
  check("without the name of the machine", !text.includes(hostname().toLowerCase()), text);
  succeeds(pocketop("telemetry", "off"));
  const crash = { message: "test", file: "crates/tui/src/app.rs", line: 1 };
  await ask({ type: "crashed", crash });
  const { usage, crashes, chosen } = await ask({ type: "telemetry" });
  check("it can be turned off", chosen && !usage && !crashes);
  const after = JSON.parse(run(paths.program, ["telemetry", "show"]).stdout);
  check("and leaves nothing behind", after.events.length === 1 && after.events[0].distinct_id === "");
}

/** What `pocketop face new` writes has to run as it is. */
async function faces() {
  const home = mkdtempSync(join(tmpdir(), "pocketop-face-"));
  const env = { ...process.env, [windows ? "APPDATA" : "XDG_CONFIG_HOME"]: home };
  try {
    console.log(succeeds(run(paths.program, ["face", "new", "mine"], { env })));
    const starter = spawn(process.execPath, ["main.ts"], {
      cwd: join(home, "pocketop", "faces", "mine"),
      env: { ...env, POCKETOP: paths.program },
    });
    let screen = "";
    for (const stream of [starter.stdout, starter.stderr]) {
      stream.setEncoding("utf8").on("data", (part) => (screen += part));
    }
    await until("the new face shows the machine", () => /● agent[^]*Memory[^]* [MG]B/.test(screen)).catch(
      (error) => failed(`${error.message}\n${screen}`),
    );
    const ended = new Promise((done) => starter.on("close", done));
    starter.stdin.write("q");
    check("q ends it", (await ended) === 0);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

const rule = (name, when, more = {}) => ({
  name,
  when,
  severity: "info",
  lasting: null,
  cooldown: null,
  except: [],
  notify: null,
  message: null,
  ...more,
});

async function configAndAlerts() {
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

  console.log(succeeds(pocketop("alerts", "list")));
  const test = meanwhile(paths.program, "alerts", "test", "local");
  check("a test message is sent", (await test.ended) === 0, test.text());
  const [message] = received;
  check("the receiver got the message", message?.body.startsWith("Test: "), JSON.stringify(received));
  check("with the header", message?.key === "secret");
  check("an unknown receiver fails", pocketop("alerts", "test", "nobody").status === 1);

  // What the interface and the app do. No restart, and nothing in the config file.
  const url = `http://127.0.0.1:${listener.address().port}/`;
  const hook = { type: "webhook", url, body: "Mine: {rule}" };
  await ask({ type: "setReceiver", name: "mine", replace: false, receiver: hook });
  const own = rule("always", "memory.used_percent > 0", { notify: ["mine"] });
  await ask({ type: "setRule", before: null, rule: own });
  await until("its message arrives", async () => received.some(({ body }) => body === "Mine: always"));
  const refused = await ask({ type: "setRule", before: "local", rule: own }).catch((error) => error);
  check("a mistake is refused", /no rule/.test(refused.message ?? refused), String(refused));
  await ask({ type: "switchRule", name: "disk full", on: false });
  const list = succeeds(pocketop("alerts", "list"));
  check("a preset is off", /^off +disk full/m.test(list), list);
  await ask({ type: "removeRule", name: "always" });
  await ask({ type: "removeReceiver", name: "mine" });
  listener.close();

  writeConfig(`${config}\n[history]\nraw = "soon"\n`);
  const mistake = pocketopAsRoot("config", "check");
  check("config check finds it", mistake.status === 1 && mistake.text.includes("soon"), mistake.text);
  await until("the agent reports it", async () => (await ask({ type: "status" })).problems.length);
  writeConfig(config);
  await until("and recovers", async () => {
    const { problems } = await ask({ type: "status" });
    return !problems.some((problem) => problem.includes("config"));
  });
}

async function records() {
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

    // Over the address of this machine. Some machines of CI send what goes to the internet through
    // a proxy on loopback, which the agent leaves out.
    const { hostname } = new URL(`http://${(await ask({ type: "status" })).address}`);
    const server = createServer((_, response) => response.end("hello"));
    await new Promise((done) => server.listen(0, done));
    try {
      await until("network use per process", async () => {
        await (await fetch(`http://${hostname}:${server.address().port}`)).text();
        const totals = await ask({ type: "usage", range: recently(), by: "app" });
        return totals.some((total) => /^node/i.test(total.name) && total.downBytes > 0);
      });
    } finally {
      server.close();
    }
  }
  await until("history", async () => {
    const metrics = ["cpu.used_percent", "disk.used_percent"];
    const query = { range: recently(), points: 100, metrics };
    const series = await ask({ type: "history", query });
    return metrics.every((metric) => series.some((s) => s.metric === metric && s.points.length > 1));
  });
  const clock = new Date();
  const look = pocketop("why", "--at", `${clock.getHours()}:${clock.getMinutes()}`);
  check("what happened a moment ago", look.text.includes("Each line is a fact"), look.text);
}

/** The test opens the interface in a real terminal, and finds the agent by itself. */
function terminal() {
  const args = ["test", "--locked", "-p", "pocketop", "--test", "terminal", "--", "--nocapture"];
  const cwd = new URL("../apps/agent/", import.meta.url);
  const result = run("cargo", args, { cwd });
  console.log(result.text);
  check("it works", result.status === 0);
  check("it uses the agent", result.text.includes("● agent"));
}

async function devices() {
  if (!foreground) {
    console.log(succeeds(asRoot(resolve(built), ["install", "--helper"])));
    if (!windows) succeeds(run("systemd-analyze", ["verify", "--man=no", "pocketop-helper.service"]));
    await until("the agent is back", async () => (await ask({ type: "status" })).address);
  }
  const device = await (foreground ? pair() : pair("--lan", "--allow-kill", "--allow-services"));
  check("it is in the list", succeeds(pocketop("devices")).includes(device.id));
  const unnamed = pocketop("devices", "allow");
  check("without a terminal, it asks nothing", unnamed.status === 1 && unnamed.text.includes("--kill"), unnamed.text);
  const status = await device.call({ type: "status" });
  check("it sees the status", status.type === "status", JSON.stringify(status));
  const forbidden = await device.call({ type: "devices" });
  check("it cannot manage devices", forbidden.type === "denied", JSON.stringify(forbidden));

  const change = { type: "switchRule", name: "disk full", on: true };
  check("it cannot change alerts", (await device.call(change)).type === "denied");
  await closeLook(device);
  if (!foreground) {
    await actions(device);
    succeeds(pocketopAsRoot("devices", "allow", device.id, "--alerts"));
    succeeds(pocketopAsRoot("devices", "deny", device.id, "--kill"));
    const [{ permissions }] = await ask({ type: "devices" });
    const isRight = permissions.alerts && permissions.services && !permissions.kill;
    check("rights are given and taken one by one", isRight, JSON.stringify(permissions));
    await allow(device, "--alerts");
    const changed = await device.call(change);
    check("it changes alerts once it may", changed.type === "done", JSON.stringify(changed));
    // The quiet hours need the same right, which it must not have in the next part.
    await allow(device);
  }
  await logAndRecording(device);
  await onlyAdministrators(device);

  succeeds(pocketop("devices", "revoke", device.id));
  await device.closed;
  const again = await device.connect();
  check("a revoked device is refused", again.reason === "unknown", JSON.stringify(again));
}

/** What every device may see. */
async function closeLook(device) {
  const busy = await watch({ cpu: true, fans: true, busiest: true });
  const { processes, programs } = busy.busiest;
  check("the busiest programs", processes > programs.length && programs.length > 0);

  const { processes: list } = await watch({ processes: true });
  const own = list.changed.find(({ pid }) => pid === process.pid);
  const look = { type: "processDetails", pid: own.pid, started: own.started };
  const details = await device.call(look);
  const isRight = details.type === "processDetails" && details.value.command.includes("e2e.mjs");
  check("a close look at a process", isRight, JSON.stringify(details));
  const other = await device.call({ ...look, started: own.started - 100 });
  check("but not at one that is gone", other.type === "failed", JSON.stringify(other));
  const around = await device.call({ type: "whyAt", time: Date.now() });
  check("and at what happened", around.type === "whyAt", JSON.stringify(around));

  // The file with the names of this machine knows it, on most machines.
  const names = await device.call({ type: "names", addresses: ["127.0.0.1", "other", "192.0.2.1"] });
  const [first, ...strange] = names.value;
  check("names of addresses", first?.address === "127.0.0.1", JSON.stringify(names));
  check("but not of any", strange.length === 2 && strange.every(({ name }) => name === null));

  const app = own.name;
  await until("use over time", async () => {
    const query = { range: recently(), by: "app", names: [app, "other"], points: 5000 };
    const { value } = await device.call({ type: "usageOver", query });
    const [series] = value;
    return value.length === 1 && series.points.length > 1 && series.points.length <= 500;
  });
  await until("single runs", async () => {
    const { value } = await device.call({ type: "runs", range: recently(), app, limit: 5000 });
    return value.some(({ pid, ended }) => pid === own.pid && ended === null);
  });
  const { kernel, addresses } = await ask({ type: "status" });
  check("kernel and addresses", kernel && !addresses.includes("127.0.0.1"), `${kernel} ${addresses}`);
}

async function logAndRecording(device) {
  const search = { service: null, severity: null, search: null, after: null, before: null, limit: 5 };
  const logs = { type: "logs", query: search };
  const set = (from, values) => ({ type: "setRecording", from, values });
  const { value: before } = await device.call({ type: "recording" });
  check("the config file decides", before.inFile.includes("everySystem"), JSON.stringify(before));
  const wanted = { ...before.values, keepRaw: "3d", ports: false };
  const quiet = { ...before.values, quietHours: "22:00-07:00" };
  for (const request of [logs, set(before.values, wanted), set(before.values, quiet)]) {
    const answer = await device.call(request);
    check(`no ${request.type} without the right`, answer.type === "denied", JSON.stringify(answer));
  }
  await permit(device, "logs", "settings");

  const lines = await device.call(logs);
  // Not every machine has a log that this user may read.
  const isFine = foreground ? lines.type !== "denied" : lines.value?.length === 5;
  check("the log", isFine, JSON.stringify(lines));
  if (lines.type === "logs" && lines.value.length > 0) {
    const query = { ...search, search: "--no-such-text-in-the-log" };
    const after = Date.now() - 60_000;
    const none = await device.call({ type: "logs", query: { ...query, after } });
    check("a search is no option", none.value?.length === 0, JSON.stringify(none));
    const range = { from: Date.now() - 3_600_000, to: Date.now() };
    const activity = await device.call({ type: "logActivity", range, service: null });
    check("lines per minute", activity.value?.length <= 61, JSON.stringify(activity));
  }

  const silent = await device.call(set(before.values, quiet));
  check("quiet hours need another right", silent.type === "denied", JSON.stringify(silent));
  const done = await device.call(set(before.values, wanted));
  check("it changes what is recorded", done.type === "done", JSON.stringify(done));
  const { value: after } = await device.call({ type: "recording" });
  check("at once", after.values.keepRaw === "3d" && !after.values.ports, JSON.stringify(after));
  const late = await device.call(set(before.values, { ...before.values, gpus: false }));
  check("an old screen undoes nothing", /meanwhile/.test(late.value), JSON.stringify(late));
  const refused = await device.call(set(wanted, { ...wanted, everySystem: "5s" }));
  check("but nothing in the config file", refused.type === "failed", JSON.stringify(refused));
  const mistake = await device.call(set(wanted, { ...wanted, keepRaw: "90d" }));
  check("and no mistakes", /history.minute/.test(mistake.value), JSON.stringify(mistake));
  const events = await ask({ type: "events", range: recently(), kinds: ["action"], limit: 50 });
  const text = "history.raw from 2d to 3d";
  check("it is recorded", events.some(({ message }) => message.includes(text)), JSON.stringify(events));
  await ask(set(wanted, { ...wanted, quietHours: "22:00-07:00" }));
  const { value: hours } = await device.call({ type: "recording" });
  check("local programs may set quiet hours", hours.values.quietHours === "22:00-07:00");
  await ask(set(hours.values, wanted));
  const undone = await device.call(set(wanted, before.before));
  check("and all of it can be undone", undone.type === "done", JSON.stringify(undone));
}

/** Only an administrator can give a right. Without one, this writes it where the agent keeps it. */
async function permit(device, ...rights) {
  if (!foreground) return allow(device, ...rights.map((right) => `--${right}`));
  await stopAgent();
  const file = join(paths.state, "devices.json");
  const devices = JSON.parse(readFileSync(file, "utf8"));
  for (const { permissions } of devices) for (const right of rights) permissions[right] = true;
  writeFileSync(file, JSON.stringify(devices));
  await startAgent();
  await until("remote access is back", async () => (await ask({ type: "status" })).address);
  await device.closed;
  const { permissions } = await device.connect();
  check(`permissions ${rights.join(" ")}`, rights.every((right) => permissions[right]));
}

/** Otherwise any program of the user could pair with itself, and use the rights of the helper. */
async function onlyAdministrators(device) {
  await allow(device);
  const rights = ["--kill", "--services", "--alerts", "--logs", "--settings"];
  const give = ["devices", "allow", device.id, ...rights];
  let answers;
  if (windows) {
    // The user of CI is an administrator. This runs the program with the rights of a normal one,
    // but returns at once and shows nothing.
    const directory = mkdtempSync(join(tmpdir(), "pocketop-e2e-"));
    const script = join(directory, "give.cmd");
    const output = join(directory, "output.txt");
    writeFileSync(script, `@"${paths.program}" ${give.join(" ")} > "${output}" 2>&1\r\n`);
    const started = run("runas", ["/trustlevel:0x20000", script]);
    for (let i = 0; i < 20 && !(existsSync(output) && statSync(output).size); i++) await sleep(500);
    if (!existsSync(output)) return console.log(`   not tried as a normal user: ${started.text}`);
    answers = [{ status: 1, text: readFileSync(output, "utf8") }];
  } else {
    if (process.getuid() === 0) return;
    const pairs = rights.map((right) => pocketop("pair", right.replace("--", "--allow-")));
    answers = [pocketop(...give), ...pairs];
  }
  for (const { status, text } of answers) {
    check("a normal user cannot give rights", status === 1 && text.includes("administrator"), text);
  }
  const { permissions } = (await ask({ type: "devices" })).find(({ id }) => id === device.id);
  check("and nothing changed", Object.values(permissions).every((may) => !may));
}

/** The agent ends the connection, and tells the device its new permissions when it comes back. */
async function allow(device, ...permissions) {
  // To take rights away needs none.
  const as = permissions.length > 0 ? pocketopAsRoot : pocketop;
  const { closed } = device;
  succeeds(as("devices", "allow", device.id, "--only", ...permissions));
  const devices = await ask({ type: "devices" });
  // Nothing happens when they are the same as before.
  if (devices.find(({ id }) => id === device.id).online) return;
  await closed;
  const { permissions: now } = await device.connect();
  const isRight = (name) => now[name] === permissions.includes(`--${name}`);
  check(`permissions${permissions.map((name) => ` ${name}`).join("") || " none"}`,
    ["kill", "services", "alerts", "logs", "settings"].every(isRight), JSON.stringify(now));
}

async function actions(device) {
  console.log("\n   Actions through the helper");
  const find = async (needs, wanted) => {
    const update = await watch(needs);
    return (update.services ?? update.processes.changed).find(wanted);
  };
  let service = "e2e-target.service";
  if (windows) {
    // Any service will do that Windows can restart, and of which nothing here depends.
    const candidates = ["Spooler", "W32Time", "Themes", "FontCache", "TrkWks", "DiagTrack"];
    const { services } = await watch({ services: true });
    const running = services.filter(({ state }) => state === "running").map(({ name }) => name);
    service = candidates.find((name) => running.includes(name));
    if (!service) throw new Error(`no service to restart among ${running.join(", ")}`);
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
  succeeds(pocketopAsRoot("stop"));
  const stopped = pocketop("status");
  check("status says so", stopped.status === 1 && stopped.text.includes("not running"), stopped.text);
  succeeds(pocketopAsRoot("start"));
  const { oldest, started } = await until("it is back", () => ask({ type: "status" }));
  check("the history survived", oldest !== null && oldest < started, `${oldest} ${started}`);
}

async function uninstall() {
  const exists = (path) => run("sudo", ["test", "-e", path]).status === 0;
  const there = windows ? existsSync : exists;
  const service = (name) =>
    windows
      ? run("sc.exe", ["query", name]).status === 0
      : ["service", "socket"].some((kind) => there(`/etc/systemd/system/${name}.${kind}`));
  const gone = () => {
    for (const name of ["pocketop", "pocketop-helper"]) check(`no service ${name}`, !service(name));
    const places = windows
      ? ["C:\\Program Files\\pocketop", "C:\\Users\\pocketop"]
      : [paths.program, "/usr/local/bin/pkt", "/run/pocketop", "/run/pocketop-helper"];
    for (const place of places) check(`no ${place}`, !there(place));
  };

  const text = succeeds(asRoot(resolve(built), ["uninstall"]));
  console.log(text);
  gone();
  if (windows) {
    check("the search path is as before", searchPath() === searchPathBefore, searchPath());
    // Windows holds it until the next restart.
    const profile = there("C:\\Windows\\ServiceProfiles\\pocketop");
    check("it tells how to delete the profile", !profile || text.includes("Remove-CimInstance"));
  }
  check("config and history are still there", there(paths.config) && there(paths.state));

  const refused = asRoot(resolve(built), ["uninstall", "--purge"], { input: "no\n" });
  check("purge asks first", refused.status === 1 && there(paths.config), refused.text);
  succeeds(asRoot(resolve(built), ["uninstall", "--purge"], { input: "yes\n" }));
  gone();
  check("no records", !there(paths.config) && !there(paths.state));
  if (!windows) check("no user", run("id", ["pocketop"]).status !== 0);
}

async function useIt() {
  await part("Status", status);
  await part("Config and alerts", configAndAlerts);
  await part("What the agent sees and records", records);
  await part("Terminal interface", terminal);
  await part("Usage data", telemetry);
  await part("A new face", faces);
  await part("A paired device", devices);
}

let agent;

async function startAgent() {
  agent = spawn(paths.program, ["agent"], { stdio: ["ignore", "inherit", "inherit"] });
  agent.ended = new Promise((done) => agent.on("exit", done));
  await until("the agent runs", () => ask({ type: "status" }));
}

async function stopAgent() {
  agent.kill();
  await agent.ended;
}

if (foreground) {
  try {
    await startAgent();
    if (!windows) {
      check("only this user can open the socket", (statSync(paths.socket).mode & 0o077) === 0);
    }
    await useIt();
  } finally {
    await stopAgent();
    rmSync(temporary, { recursive: true, force: true });
  }
} else {
  if (process.env.CI !== "true") {
    throw new Error("This changes the system. Run it with --foreground, or in CI.");
  }
  if (await part("Install", install)) {
    await useIt();
    await part("Stop and start", stopAndStart);
  }
  if (failures.length > 0) {
    const log = windows
      ? run("cmd", ["/c", "type", join(paths.state, "agent.log")])
      : run("sudo", ["journalctl", "--no-pager", "-n", "100", "-u", "pocketop*"]);
    console.log(`\nLog of the agent:\n${log.text}`);
  }
  await part("Uninstall", uninstall);
}
if (failures.length > 0) {
  console.error(`\nThis did not work:\n- ${failures.join("\n- ")}`);
  process.exit(1);
}
console.log("\nEverything works.");
process.exit(0);
