/** The first one is ours. Then the viewers, the one that can do both, and the ones with a web page. */
export const TOOLS = ["Pocketop", "btop", "Glances", "atop", "Beszel", "Netdata"] as const;

/** A text says what a tool does instead of the whole thing. Sources: `research/alternatives.md`. */
type Can = boolean | string;

export const FEATURES: { name: string; can: Record<(typeof TOOLS)[number], Can> }[] = [
  {
    name: "Live in your terminal",
    can: { Pocketop: true, btop: true, Glances: true, atop: true, Beszel: false, Netdata: false },
  },
  {
    name: "What ran last Tuesday",
    can: { Pocketop: true, btop: false, Glances: false, atop: true, Beszel: false, Netdata: "groups of programs" },
  },
  {
    name: "Network use of each program",
    can: {
      Pocketop: true,
      btop: false,
      Glances: "containers",
      atop: "with an extra module",
      Beszel: "containers",
      Netdata: "services and containers",
    },
  },
  {
    name: "Where each one connects",
    can: { Pocketop: true, btop: false, Glances: false, atop: false, Beszel: false, Netdata: "live, with an account" },
  },
  {
    name: "Alerts that reach you",
    can: { Pocketop: true, btop: false, Glances: "runs your command", atop: false, Beszel: true, Netdata: true },
  },
  {
    name: "An Android app",
    can: { Pocketop: true, btop: false, Glances: false, atop: false, Beszel: false, Netdata: "on a paid plan" },
  },
  {
    name: "A web page",
    can: { Pocketop: false, btop: false, Glances: true, atop: false, Beszel: true, Netdata: true },
  },
];

/**
 * Percent of one core and MB of own memory, as `docs/performance.md` has them. `from` is the name in
 * the raw results, which a test compares with these.
 */
type Cost = { cpu: number; memory: number; from: string };

/** Our screen and the service at the same time. The screens of the others keep no history. */
export const BOTH: Cost = { cpu: 0.3, memory: 2.9, from: "pocketop-list-with-service" };

export const COSTS: { when: string; of: Partial<Record<(typeof TOOLS)[number], Cost>> }[] = [
  {
    when: "while you watch",
    of: {
      Pocketop: { cpu: 0.3, memory: 1.1, from: "pocketop-list" },
      btop: { cpu: 0.43, memory: 1.3, from: "btop-1s" },
      Glances: { cpu: 6.3, memory: 37, from: "glances-1s" },
      atop: { cpu: 2.7, memory: 6.4, from: "atop-1s" },
    },
  },
  {
    when: "while it records",
    of: {
      Pocketop: { cpu: 0.012, memory: 1.9, from: "pocketop-service" },
      atop: { cpu: 0.004, memory: 5.4, from: "atop-service" },
      Beszel: { cpu: 0.012, memory: 24, from: "beszel" },
      Netdata: { cpu: 2.7, memory: 131, from: "netdata" },
    },
  },
];
