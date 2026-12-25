/** Where this website lives. The install commands in the README and in `docs` name it too. */
export const SITE = "https://pocketop.damnlabs.com";
export const REPOSITORY = "pixelactstudio/pocketop";
export const GITHUB = `https://github.com/${REPOSITORY}`;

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

/** Links that never change, see `packaging/README.md`. */
export function downloads(channel: Channel) {
  return channel === "stable"
    ? `${GITHUB}/releases/latest/download`
    : `${GITHUB}/releases/download/nightly`;
}

export type System = "linux" | "macos" | "windows";

/** One of the archives with all ready-made frontends. A release has all of them or, mostly, none. */
export const FRONTENDS_ARCHIVE = "pocketop-frontends-x86_64-unknown-linux-gnu.tar.gz";

/** Downloads all ready-made frontends. The same commands are in `docs/frontends.md`. */
export function frontendsCommand(system: System, channel: Channel = "stable") {
  const from = downloads(channel);
  if (system === "windows") {
    return `$system = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' }
$file = "pocketop-frontends-$system-pc-windows-msvc.zip"
Invoke-WebRequest "${from}/$file" -OutFile "$env:TEMP\\$file"
Expand-Archive "$env:TEMP\\$file" "$env:APPDATA\\pocketop\\frontends" -Force`;
  }
  const [target, tar] =
    system === "linux"
      ? ["$(uname -m)-unknown-linux-gnu", "tar -xz --no-same-owner"]
      : ["$(uname -m | sed s/arm64/aarch64/)-apple-darwin", "tar -xz"];
  return `mkdir -p ~/.config/pocketop/frontends
curl -fsSL "${from}/pocketop-frontends-${target}.tar.gz" |
  ${tar} -C ~/.config/pocketop/frontends`;
}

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
    system: "Frontends",
    icon: "terminal",
    note: "Not needed: ten more interfaces for the terminal. Each archive has all of them",
    files: [
      { name: "pocketop-frontends-x86_64-unknown-linux-gnu.tar.gz", icons: ["linux"], label: "Linux", chip: "x86-64" },
      { name: "pocketop-frontends-aarch64-unknown-linux-gnu.tar.gz", icons: ["linux"], label: "Linux", chip: "ARM64" },
      { name: "pocketop-frontends-x86_64-pc-windows-msvc.zip", icons: ["windows"], label: "Windows", chip: "x86-64" },
      { name: "pocketop-frontends-aarch64-pc-windows-msvc.zip", icons: ["windows"], label: "Windows", chip: "ARM64" },
      { name: "pocketop-frontends-aarch64-apple-darwin.tar.gz", icons: ["apple"], label: "macOS", chip: "Apple silicon" },
      { name: "pocketop-frontends-x86_64-apple-darwin.tar.gz", icons: ["apple"], label: "macOS", chip: "Intel" },
    ],
  },
];
