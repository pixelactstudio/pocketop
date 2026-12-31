/** Where this website lives. The install commands in the README and in `docs` name it too. */
export const SITE = "https://pocketop.damnlabs.com";
export const REPOSITORY = "pixelactstudio/pocketop";
export const GITHUB = `https://github.com/${REPOSITORY}`;

/** Where usage data and crash reports end up: PostHog in the United States. The token only lets one send. */
export const POSTHOG = {
  token: "phc_vsxib85P8DqsUWmbNmJ7mMHVKLQvrTuvVijnjYbiY2vc",
  api: "https://us.i.posthog.com",
  assets: "https://us-assets.i.posthog.com",
  ui: "https://us.posthog.com",
};

export type Channel = "stable" | "nightly";
export type Shell = "sh" | "powershell";

/** The command that installs the program and the agent. */
export function installCommand(shell: Shell, channel: Channel = "stable") {
  if (shell === "sh") {
    return `curl -fsSL ${SITE}/install.sh | sh${channel === "nightly" ? " -s -- --nightly" : ""}`;
  }
  return channel === "nightly"
    ? `& ([scriptblock]::Create((irm ${SITE}/install.ps1))) -Nightly`
    : `irm ${SITE}/install.ps1 | iex`;
}

/** AI agents for the terminal, and the memory that each reads at the start of a session. */
export const AGENTS = [
  { id: "claude", icon: "claude", label: "Claude Code", folder: "~/.claude", file: "CLAUDE.md" },
  { id: "codex", icon: "openai", label: "Codex", folder: "~/.codex", file: "AGENTS.md" },
] as const;

/** Adds `public/agents.md` to that memory. `docs/ai-agents.md` has the same commands and the same text. */
export function tellCommand({ folder, file }: (typeof AGENTS)[number], shell: Shell) {
  return shell === "sh"
    ? `mkdir -p ${folder} && curl -fsSL ${SITE}/agents.md >> ${folder}/${file}`
    : `New-Item -ItemType Directory -Force ${folder} | Out-Null
irm ${SITE}/agents.md | Add-Content ${folder}/${file}`;
}

const PACKAGES = `${SITE}/packages`;

/**
 * How to install, update and remove it, for each way. No comments in them: zsh takes those for commands.
 * `docs/install.md` has the same commands to install it. The repositories have only releases, no nightly
 * builds. Whole paths, where sudo may not look in that directory or may find the one of the script first.
 */
export const WAYS = [
  {
    id: "sh",
    icon: "linux",
    label: "Linux, macOS",
    install: installCommand("sh"),
    update: installCommand("sh"),
    remove: "sudo /usr/local/bin/pocketop uninstall",
    note: "From version 0.2.0 on, pocketop update does the same. Config and history stay when you remove it. With --purge, they go as well.",
  },
  {
    id: "powershell",
    icon: "windows",
    label: "Windows",
    install: installCommand("powershell"),
    update: installCommand("powershell"),
    remove: "pocketop uninstall",
    note: "All of it in PowerShell as administrator. From version 0.2.0 on, pocketop update does the same. Config and history stay when you remove it. With --purge, they go as well.",
  },
  {
    id: "apt",
    icon: "debian",
    label: "Debian, Ubuntu",
    install: `curl -fsSL ${PACKAGES}/pocketop.asc | sudo tee /etc/apt/keyrings/pocketop.asc > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/pocketop.asc] ${PACKAGES}/apt stable main" | sudo tee /etc/apt/sources.list.d/pocketop.list
sudo apt update && sudo apt install pocketop`,
    update: "sudo apt update && sudo apt upgrade",
    remove: `sudo apt remove pocketop
sudo rm /etc/apt/sources.list.d/pocketop.list /etc/apt/keyrings/pocketop.asc`,
    note: "Updates come with those of the system. To delete config and history too, use purge instead of remove.",
  },
  {
    id: "dnf",
    icon: "fedora",
    label: "Fedora",
    install: `sudo curl -fsSL -o /etc/yum.repos.d/pocketop.repo ${PACKAGES}/rpm/pocketop.repo
sudo dnf install pocketop`,
    update: "sudo dnf upgrade",
    remove: `sudo dnf remove pocketop
sudo rm /etc/yum.repos.d/pocketop.repo`,
    note: "Updates come with those of the system. Config and history stay when you remove it. To delete them, run sudo pocketop uninstall --purge before.",
  },
  {
    id: "zypper",
    icon: "opensuse",
    label: "openSUSE",
    install: `sudo zypper addrepo ${PACKAGES}/rpm/pocketop.repo
sudo zypper install pocketop`,
    update: "sudo zypper refresh && sudo zypper update pocketop",
    remove: `sudo zypper remove pocketop
sudo zypper removerepo pocketop`,
    note: "For Tumbleweed. Leap works from version 0.2.0 on. Updates come with those of the system. Config and history stay when you remove it. To delete them, run sudo pocketop uninstall --purge before.",
  },
  {
    id: "pacman",
    icon: "archlinux",
    label: "Arch",
    install: `curl -fsSL ${PACKAGES}/pocketop.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key 19A17594B3215551B4B4974167BE5A53A38CDA42
printf '\\n[pocketop]\\nServer = ${PACKAGES}/arch/$arch\\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Syu pocketop
sudo /usr/bin/pocketop install`,
    update: "sudo pacman -Syu",
    remove: `sudo pacman -Rs pocketop
sudo sed -i '/^\\[pocketop\\]$/,+1d' /etc/pacman.conf`,
    note: "Updates come with those of the system, also with yay and paru. Config and history stay when you remove it. To delete them, run sudo pocketop uninstall --purge before.",
  },
  {
    id: "brew",
    icon: "apple",
    label: "Homebrew",
    install: `brew install pixelactstudio/tap/pocketop
sudo "$(brew --prefix)/bin/pocketop" install`,
    update: `brew upgrade pocketop
sudo "$(brew --prefix)/bin/pocketop" install`,
    remove: `sudo "$(brew --prefix)/bin/pocketop" uninstall
brew uninstall pocketop`,
    note: "The lines with sudo are for the agent, which records the history and sends alerts.",
  },
  {
    id: "scoop",
    icon: "windows",
    label: "Scoop",
    install: `scoop install git
scoop bucket add pixelactstudio https://github.com/pixelactstudio/scoop-bucket
scoop install pocketop`,
    update: "scoop update pocketop",
    remove: `& "$(scoop prefix pocketop)\\pocketop.exe" uninstall
scoop uninstall pocketop`,
    note: 'For history and alerts, run & "$(scoop prefix pocketop)\\pocketop.exe" install as administrator, and again after each update. The first line to remove it needs an administrator too, and is only for that.',
  },
] as const;

/** Links that never change, see `packaging/README.md`. */
export function downloads(channel: Channel) {
  return channel === "stable"
    ? `${GITHUB}/releases/latest/download`
    : `${GITHUB}/releases/download/nightly`;
}

/** One of the ready-made faces. A release has all of them or, mostly, none. */
export const FACE_ARCHIVE = "pocketop-face-panels-x86_64-unknown-linux-gnu.tar.gz";

/** The Android app. A phone that opens this link starts the download. */
export const APK = "pocketop-android.apk";

export const releaseNotes = (channel: Channel) =>
  `${GITHUB}/releases/${channel === "stable" ? "latest" : "tag/nightly"}`;

/** Every file of a release. Names and targets are those of `.github/workflows/build.yml`. */
export const FILES = [
  {
    system: "Linux",
    icon: "linux",
    note: "systemd, glibc 2.34 or newer: Debian 12, Ubuntu 22.04, Fedora, Arch and later",
    files: [
      { name: "pocketop-amd64.deb", icons: ["debian", "ubuntu"], label: "Debian, Ubuntu", chip: "x86-64" },
      { name: "pocketop-arm64.deb", icons: ["debian", "ubuntu"], label: "Debian, Ubuntu", chip: "ARM64" },
      { name: "pocketop-amd64.rpm", icons: ["fedora", "opensuse"], label: "Fedora, openSUSE", chip: "x86-64" },
      { name: "pocketop-arm64.rpm", icons: ["fedora", "opensuse"], label: "Fedora, openSUSE", chip: "ARM64" },
      { name: "pocketop-x86_64-unknown-linux-gnu.tar.gz", icons: ["archlinux", "linux"], label: "Arch and any other", chip: "x86-64" },
      { name: "pocketop-aarch64-unknown-linux-gnu.tar.gz", icons: ["archlinux", "linux"], label: "Arch and any other", chip: "ARM64" },
    ],
  },
  {
    system: "Windows",
    icon: "windows",
    note: "Windows 10 or newer. The program is not signed yet, so Windows warns about it",
    files: [
      { name: "pocketop-x86_64-pc-windows-msvc.zip", icons: ["windows"], label: "Archive", chip: "x86-64" },
      { name: "pocketop-aarch64-pc-windows-msvc.zip", icons: ["windows"], label: "Archive", chip: "ARM64" },
    ],
  },
  {
    system: "macOS",
    icon: "apple",
    note: "Best effort: it builds and runs, but sees less than on the other systems",
    files: [
      { name: "pocketop-aarch64-apple-darwin.tar.gz", icons: ["apple"], label: "Archive", chip: "Apple silicon" },
      { name: "pocketop-x86_64-apple-darwin.tar.gz", icons: ["apple"], label: "Archive", chip: "Intel" },
    ],
  },
  {
    system: "Android",
    icon: "android",
    note: "Android 7 or newer. The app needs Pocketop on the machine you want to see",
    files: [{ name: APK, icons: ["android"], label: "App", chip: "ARM64" }],
  },
  {
    system: "Faces",
    icon: "terminal",
    note: "Not needed: ten more interfaces for the terminal. Each archive has all of them, and pocketop face install gets a single one",
    files: [
      { name: "pocketop-faces-x86_64-unknown-linux-gnu.tar.gz", icons: ["linux"], label: "Linux", chip: "x86-64" },
      { name: "pocketop-faces-aarch64-unknown-linux-gnu.tar.gz", icons: ["linux"], label: "Linux", chip: "ARM64" },
      { name: "pocketop-faces-x86_64-pc-windows-msvc.zip", icons: ["windows"], label: "Windows", chip: "x86-64" },
      { name: "pocketop-faces-aarch64-pc-windows-msvc.zip", icons: ["windows"], label: "Windows", chip: "ARM64" },
      { name: "pocketop-faces-aarch64-apple-darwin.tar.gz", icons: ["apple"], label: "macOS", chip: "Apple silicon" },
      { name: "pocketop-faces-x86_64-apple-darwin.tar.gz", icons: ["apple"], label: "macOS", chip: "Intel" },
    ],
  },
];
