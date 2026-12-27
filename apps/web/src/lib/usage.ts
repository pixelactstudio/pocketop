/** What downloaded how many GB on the invented server in 30 days, counted in different ways. */
export const TOTAL = 734;

/** The name, more about it, and the GB. The one with the most is first. */
export const USAGE = {
  App: [
    ["steam", "Run by ana", 286],
    ["ollama", "Run by ollama.service", 164],
    ["firefox", "Run by ana", 118],
    ["docker", "Run by docker.service", 87],
    ["syncthing", "Run by syncthing.service", 52],
    ["others", "61 apps", 27],
  ],
  User: [
    ["ana", "With steam, firefox and syncthing", 456],
    ["ollama", "With ollama", 164],
    ["root", "With docker and 58 others", 114],
  ],
  Service: [
    ["no service", "steam, firefox and others", 431],
    ["ollama", "ollama.service", 164],
    ["docker", "docker.service", 87],
    ["syncthing", "syncthing.service", 52],
  ],
  Address: [
    ["203.0.113.18", "For steam", 281],
    ["198.51.100.7", "For ollama", 164],
    ["203.0.113.40", "For docker", 87],
    ["192.0.2.61", "For syncthing", 52],
    ["others", "2,140 addresses", 150],
  ],
} as const;

export type Group = keyof typeof USAGE;

/** The answer to where it all went. */
export const ANSWER: Record<Group, string> = {
  App: "Steam took the most.",
  User: "Ana took the most.",
  Service: "Mostly outside services.",
  Address: "One address took the most.",
};
