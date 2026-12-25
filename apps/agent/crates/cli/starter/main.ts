// A frontend for Pocketop. Change anything: it is yours.
//
// `pocketop api` does the work. It takes one JSON text per line and answers in the same way, so this
// could be any language. protocol.d.ts has everything you can ask for and get.
// The guide: https://pocketop.damnlabs.com/docs/frontends

import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import type { Alert, Message, Needs, Process, Reply, Request, Snapshot, Update } from "./protocol";

// ---------------------------------------------------------------- Talking to Pocketop

// Pocketop says where it is. Without that, this also runs on its own with `node main.ts`.
const api = spawn(process.env.POCKETOP ?? "pocketop", ["api"], { stdio: ["pipe", "pipe", "ignore"] });
api.on("error", (error) => fail(`Cannot start pocketop: ${error.message}`));
api.on("exit", () => fail("pocketop api has ended"));
api.stdin.on("error", () => {});

const open = new Map<number, (reply: Reply) => void>();
let lastId = 0;

function ask(request: Request): Promise<Reply> {
  const id = ++lastId;
  api.stdin.write(`${JSON.stringify({ id, request })}\n`);
  return new Promise((resolve) => open.set(id, resolve));
}

createInterface({ input: api.stdout }).on("line", (line) => {
  const message: Message = JSON.parse(line);
  if (message.type === "reply") {
    open.get(message.id)?.(message.reply);
    open.delete(message.id);
  } else if (message.type === "update") {
    apply(message.update);
  } else if (message.type === "alerts") {
    alerts = message.alerts;
  } else if (message.type === "source") {
    hasAgent = message.agent;
    if (!hasAgent) alerts = [];
  }
  draw();
});

// ---------------------------------------------------------------- What we know

const machine: Partial<Snapshot> = {};
const processes = new Map<number, Process>();
const cpuHistory: number[] = [];
let alerts: Alert[] = [];
let hasAgent = false;

/** An update only has what changed. Everything else is null and stays as it was. */
function apply({ processes: changes, ...update }: Update) {
  for (const [key, value] of Object.entries(update)) {
    if (value !== null) Object.assign(machine, { [key]: value });
  }
  for (const pid of changes?.gone ?? []) processes.delete(pid);
  for (const process of changes?.changed ?? []) processes.set(process.pid, process);
  if (machine.cpu) cpuHistory.push(machine.cpu.usage);
  if (cpuHistory.length > 1000) cpuHistory.shift();
}

// ---------------------------------------------------------------- The screen

const color = (code: number) => (text: string) => `\x1b[38;5;${code}m${text}\x1b[39m`;
const [dim, blue, green, red] = [color(244), color(75), color(114), color(203)];
const bold = (text: string) => `\x1b[1m${text}\x1b[22m`;
const inverse = (text: string) => `\x1b[7m${text}\x1b[27m`;

let selected = 0;
/** The process that the question at the bottom is about. */
let ending: Process | null = null;
let notice = "";

const busiest = () => [...processes.values()].sort((a, b) => b.cpu - a.cpu || b.memory - a.memory);

/** Names come from other programs. Without this, they could send commands to your terminal. */
const clean = (text: string) => text.replace(/[\x00-\x1f\x7f-\x9f]/g, " ");
const fit = (text: string, width: number) => clean(text).slice(0, width).padEnd(width);

function size(bytes: number) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  const unit = Math.min(Math.floor(Math.log2(Math.max(bytes, 1)) / 10), units.length - 1);
  return `${(bytes / 1024 ** unit).toFixed(unit > 2 ? 1 : 0)} ${units[unit]}`;
}

/** Rows of a graph with values from 0 to 100, the newest on the right. */
function graph(values: number[], width: number, height: number) {
  const shown = values.slice(-width);
  return Array.from({ length: height }, (_, row) => {
    const bars = shown.map((value) => {
      const eighths = Math.round((value / 100) * height * 8) - (height - 1 - row) * 8;
      return " ▁▂▃▄▅▆▇█"[Math.max(0, Math.min(8, eighths))];
    });
    return bars.join("").padStart(width);
  });
}

function draw() {
  const { columns: width = 80, rows: height = 24 } = process.stdout;
  const { cpu, memory } = machine;
  const lines: string[] = [];

  const source = hasAgent ? green("● agent") : dim("○ no agent");
  lines.push(`${bold("My Pocketop")}  ${dim(fit(cpu?.model ?? "", Math.max(0, width - 26)))}  ${source}`, "");

  lines.push(`${bold("CPU")} ${blue(`${(cpu?.usage ?? 0).toFixed(0)}%`)}`);
  lines.push(...graph(cpuHistory, width, 6).map(blue), "");

  if (memory) {
    const full = Math.round((memory.used / memory.total) * width);
    lines.push(`${bold("Memory")} ${green(size(memory.used))} ${dim(`of ${size(memory.total)}`)}`);
    lines.push(green("━".repeat(full)) + dim("─".repeat(width - full)), "");
  }

  for (const alert of alerts.slice(0, 3)) lines.push(red(fit(`! ${alert.message}`, width)));

  const list = busiest();
  selected = Math.max(0, Math.min(selected, list.length - 1));
  const room = Math.max(1, height - lines.length - 2);
  const first = Math.max(0, selected - room + 1);
  const nameWidth = Math.max(8, width - 28);
  lines.push(dim(`${"PROGRAM".padEnd(nameWidth)}${"PID".padStart(8)}${"CPU".padStart(8)}${"MEMORY".padStart(11)}`));
  list.slice(first, first + room).forEach((program, index) => {
    const numbers = [
      String(program.pid).padStart(8),
      `${program.cpu.toFixed(1)}%`.padStart(8),
      size(program.memory).padStart(11),
    ];
    const line = fit(program.name, nameWidth) + numbers.join("");
    lines.push(first + index === selected ? inverse(line) : line);
  });
  while (lines.length < height - 1) lines.push("");

  const question = ending && `End ${clean(ending.name)} (${ending.pid})? y to end it, any other key to leave it`;
  lines.length = height - 1;
  lines.push(question ? red(question) : notice ? clean(notice) : dim("↑↓ move   x end   q quit"));
  process.stdout.write(`\x1b[H${lines.map((line) => `${line}\x1b[K`).join("\r\n")}`);
}

// ---------------------------------------------------------------- Keys

async function onKey(key: string) {
  notice = "";
  if (ending) {
    const { pid, started, name } = ending;
    ending = null;
    if (key === "y") {
      const reply = await ask({ type: "kill", pid, started });
      notice = reply.type === "failed" ? reply.value : `Asked ${name} to end`;
    }
  } else if (key === "q" || key === "\x03") {
    process.exit();
  } else if (key === "\x1b[A" || key === "k") {
    selected -= 1;
  } else if (key === "\x1b[B" || key === "j") {
    selected += 1;
  } else if (key === "x") {
    ending = busiest()[selected] ?? null;
  }
  draw();
}

// ---------------------------------------------------------------- Start and end

function fail(problem: string): never {
  restore();
  console.error(problem);
  process.exit(1);
}

let isRestored = false;

/** Gives the terminal back as it was. Only once: again, it would write over the error. */
function restore() {
  if (isRestored) return;
  isRestored = true;
  if (process.stdin.isTTY) process.stdin.setRawMode(false);
  process.stdout.write("\x1b[?7h\x1b[?25h\x1b[?1049l");
}

process.on("uncaughtException", (error) => fail(error.stack ?? String(error)));
process.on("exit", restore);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.on(signal, () => process.exit());

// Another screen, no cursor, and no line breaks at the right edge.
process.stdout.write("\x1b[?1049h\x1b[?25l\x1b[?7l");
if (process.stdin.isTTY) process.stdin.setRawMode(true);
process.stdin.setEncoding("utf8").on("data", onKey);
process.stdout.on("resize", draw);

// Ask only for what you show: that keeps Pocketop light. What is missing here counts as false.
ask({ type: "watch", needs: { cpu: true, memory: true, processes: true } as Needs });
draw();
