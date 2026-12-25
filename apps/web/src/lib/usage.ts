/** What downloaded how many GB on the invented server in 30 days, counted in different ways. */
export const TOTAL = 734;

export const USAGE = {
  App: [
    ["steam", "ana", 286],
    ["ollama", "ollama.service", 164],
    ["firefox", "ana", 118],
    ["docker", "docker.service", 87],
    ["syncthing", "syncthing.service", 52],
    ["others", "61 apps", 27],
  ],
  User: [
    ["ana", "steam, firefox, syncthing", 456],
    ["ollama", "ollama", 164],
    ["root", "docker and 58 others", 114],
  ],
  Service: [
    ["ollama", "ollama.service", 164],
    ["docker", "docker.service", 87],
    ["syncthing", "syncthing.service", 52],
    ["no service", "steam, firefox and others", 431],
  ],
  Address: [
    ["203.0.113.18", "steam", 281],
    ["198.51.100.7", "ollama", 164],
    ["203.0.113.40", "docker", 87],
    ["192.0.2.61", "syncthing", 52],
    ["others", "2,140 addresses", 150],
  ],
} as const;

export type Group = keyof typeof USAGE;
