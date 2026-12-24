import day from "./day.json" with { type: "json" };

/** One day of an invented home server, a value every four minutes. Rates are MB/s, the rest percent. */
const { cpu, memory, down, up, read, written } = day;

export const LAST = cpu.length - 1;
const CORES = 32;

export type Metric = "cpu" | "memory" | "network" | "disk";

/** The clock time of a value. The day starts at 08:16. */
export function clock(at: number) {
  const minutes = (at * 4 + 8 * 60 + 16) % (24 * 60);
  return [Math.floor(minutes / 60), minutes % 60].map((part) => String(part).padStart(2, "0")).join(":");
}

/** The value that is nearest to a full hour. */
export const hour = (hour: number) => ((hour * 60 - 8 * 60 - 16 + 24 * 60) % (24 * 60)) / 4;

/** The line of a graph that is as wide as the day and 100 high. */
export const trace = (line: number[], max: number) =>
  `M${line.map((value, x) => `${x} ${(100 - (value / max) * 100).toFixed(1)}`).join("L")}`;

const cores = (value: number) => `${value.toFixed(value < 0.1 ? 2 : 1)} cores`;
const rate = (value: number) => `${value.toFixed(value < 0.1 ? 2 : 1)} MB/s`;

export const METRICS: Record<
  Metric,
  { label: string; max: number; scale: string; lines: number[][]; value: (at: number) => string; of: (use: Use) => string }
> = {
  cpu: {
    label: "CPU",
    max: 100,
    scale: "100%",
    lines: [cpu],
    value: (at) => `${cpu[at]}%`,
    of: (use) => cores(use.cpu),
  },
  memory: {
    label: "Memory",
    max: 100,
    scale: "64 GB",
    lines: [memory],
    value: (at) => `${memory[at]}%`,
    of: (use) => `${use.memory.toFixed(1)} GB`,
  },
  network: {
    label: "Network",
    max: 50,
    scale: "50 MB/s",
    lines: [up, down],
    value: (at) => `${up[at]} up, ${down[at]} MB/s down`,
    of: (use) => rate(use.network),
  },
  disk: {
    label: "Disk",
    max: 250,
    scale: "250 MB/s",
    lines: [read, written],
    value: (at) => `${read[at]} read, ${written[at]} MB/s written`,
    of: (use) => rate(use.disk),
  },
};

/** Moments worth a look, and what to look at. */
export const MOMENTS: { question: string; metric: Metric; at: number }[] = [
  { question: "What made the fans spin at three?", metric: "cpu", at: 284 },
  { question: "What took the whole upload?", metric: "network", at: 279 },
  { question: "Why was the disk so busy after eight?", metric: "disk", at: 358 },
];

interface Program {
  name: string;
  of: string;
  /** GB */
  memory: number;
  /** Its part of what the two big jobs leave over. */
  cpu: number;
  network: number;
  disk: number;
}

export type Use = Program;

const PROGRAMS: Program[] = [
  { name: "postgres", of: "postgresql.service", memory: 8.4, cpu: 0.41, network: 0.02, disk: 0.55 },
  { name: "node", of: "shop", memory: 2.7, cpu: 0.14, network: 0.3, disk: 0.12 },
  { name: "dockerd", of: "docker.service", memory: 1.1, cpu: 0.1, network: 0.04, disk: 0.08 },
  { name: "java", of: "minecraft", memory: 6.4, cpu: 0.08, network: 0.12, disk: 0.1 },
  { name: "jellyfin", of: "jellyfin.service", memory: 2.2, cpu: 0.07, network: 0.5, disk: 0.11 },
  { name: "ollama", of: "ollama.service", memory: 14.2, cpu: 0.04, network: 0.01, disk: 0.02 },
];

/** What ran at a moment, the one that used the most first. */
export function ran(at: number, metric: Metric): Use[] {
  const backup = up[at]! > 10;
  const video = day.gpu[at]! > 20;
  const uses: Use[] = [];
  const left = { cpu: (cpu[at]! / 100) * CORES, network: up[at]! + down[at]!, disk: read[at]! + written[at]! };
  /** A job takes a part of what is left. */
  const job = (program: Program) => {
    const use = { ...program };
    for (const key of ["cpu", "network", "disk"] as const) {
      use[key] = left[key] * program[key];
      left[key] -= use[key];
    }
    uses.push(use);
  };
  if (backup) job({ name: "restic", of: "backup.service", memory: 1.9, cpu: 0.139, network: 0.98, disk: 0.7 });
  if (video) job({ name: "ffmpeg", of: "jellyfin.service", memory: 6.2, cpu: 0.885, network: 0.05, disk: 0.85 });
  for (const program of PROGRAMS) {
    uses.push({
      ...program,
      cpu: left.cpu * program.cpu,
      network: left.network * program.network,
      disk: left.disk * program.disk,
    });
  }
  return uses.sort((a, b) => b[metric] - a[metric]).slice(0, 5);
}
