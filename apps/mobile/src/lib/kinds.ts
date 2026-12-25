// Which mark a program, a service, a container or an image gets: the logo of what it is, or a sign
// for its kind. Names come from the kernel and from systemd, so they are cut after 15 letters,
// carry versions and hashes, or are the instance of a unit.
import type { IconName } from '../ui/icons.ts';

/** The signs for what has no logo. Change here which icon stands for which kind. */
export const SIGN_OF = {
  kernel: 'kernel',
  updates: 'updates',
  shell: 'shell',
  /** A part of the system that is known. */
  system: 'system',
  /** A service that nobody else knows. */
  service: 'service',
  network: 'network',
  sound: 'sound',
  screen: 'graphics',
  storage: 'disk',
  database: 'database',
  container: 'container',
  build: 'build',
  runtime: 'runtime',
  browser: 'ports',
  monitoring: 'monitoring',
  security: 'security',
  time: 'clock',
  printing: 'printer',
  mail: 'email',
  vm: 'vm',
  game: 'game',
  ai: 'ai',
  media: 'media',
  editor: 'editor',
  power: 'power',
  bluetooth: 'bluetooth',
  hardware: 'hardware',
  /** A user of the machine. */
  user: 'user',
  /** Everything else, added up. */
  rest: 'app',
  /** A program that nobody else knows. */
  program: 'program',
} satisfies Record<string, IconName>;

export type Kind = keyof typeof SIGN_OF;

/** What a name without a mark of its own stands for. */
export type Fallback = 'program' | 'service' | 'container' | 'user';

/**
 * A logo, or `.kind`, and the names that get it, split by commas. The name of a logo counts without
 * being listed. Capitals do not matter. The logo file is made from the keys of this table.
 */
const table = (): Record<string, string> => ({
  pocketop: '',

  // Systems.
  linux: '',
  debian: '',
  ubuntu: '',
  fedora: '',
  raspberrypi: '',
  apple: '',
  archlinux: 'mkinitcpio',
  alpinelinux: 'alpine',
  nixos: '',
  proxmox: 'pveproxy,pvedaemon,pvestatd,pmxcfs,pve-cluster,pve-firewall,qmeventd',
  opensuse: '',

  // Databases and queues.
  postgresql: 'postgres,postmaster,pg_ctl,pg_dump,pg_restore,pg_isready,pg_ctlcluster,psql,initdb,pgvector,pgbouncer',
  mysql: 'mysqld,mysqld_safe',
  mariadb: 'mariadbd,mariadb-install-db,mariadb-dump',
  redis: 'redis-server,redis-cli,redis-sentinel,valkey,valkey-server',
  mongodb: 'mongod,mongos,mongosh,mongo',
  sqlite: 'sqlite3',
  influxdb: 'influxd,influx,telegraf',
  clickhouse: 'clickhouse-server,clickhouse-serv,clickhouse-client',
  elasticsearch: 'elastic',
  meilisearch: '',
  cockroachlabs: 'cockroach,cockroachdb',
  apachecassandra: 'cassandra',
  neo4j: '',
  timescale: 'timescaledb',
  qdrant: '',
  rabbitmq: 'rabbitmq-server,beam.smp',
  apachekafka: 'kafka',
  natsdotio: 'nats,nats-server',
  eclipsemosquitto: 'mosquitto',
  etcd: '',
  vault: '',
  prisma: 'schema-engine,query-engine',
  drizzle: 'drizzle-kit,drizzl',

  // Web servers and proxies.
  nginx: '',
  apache: 'apache2,httpd',
  caddy: '',
  traefikproxy: 'traefik',
  haproxy: '',
  envoyproxy: 'envoy',
  kong: '',
  cloudflare: 'cloudflared,wrangler,wrangl,workerd',
  apachetomcat: 'tomcat,catalina',
  pm2: '',
  gunicorn: '',
  nginxproxymanager: 'nginx-proxy-manager',

  // Containers, clusters, virtual machines.
  docker: 'dockerd,docker-proxy,docker-init,docker-compose,docker-buildx,docker-entrypoint.sh,buildkitd',
  containerd: 'containerd-shim,containerd-shim-runc-v2',
  podman: 'conmon',
  kubernetes: 'kubelet,kubectl,kube-apiserver,kube-proxy,kube-scheduler,kube-controller-manager',
  k3s: '',
  helm: '',
  portainer: '',
  terraform: '',
  ansible: 'ansible-playbook',
  opentofu: 'tofu',
  coolify: '',
  qemu: 'qemu-system,qemu-system-x86_64,qemu-system-x86,qemu-system-aarch64,qemu-kvm,kvm',
  virtualbox: 'vboxheadless,vboxsvc,virtualboxvm',
  linuxcontainers: 'lxc,lxd,lxcfs,incus,incusd',

  // Media.
  jellyfin: '',
  plex: 'plex media server,plexmediaserver,plex transcoder',
  emby: 'embyserver',
  kodi: 'kodi.bin',
  sonarr: '',
  radarr: '',
  qbittorrent: 'qbittorrent-nox',
  transmission: 'transmission-daemon,transmission-gtk,transmission-qt',
  deluge: 'deluged,deluge-web',
  immich: 'immich-server',
  audiobookshelf: '',
  ffmpeg: 'ffprobe,ffplay',
  vlcmediaplayer: 'vlc',
  mpv: '',
  obsstudio: 'obs',
  spotify: 'spotify-launcher',

  // Home automation.
  homeassistant: 'hass,home-assistant',
  esphome: '',
  zigbee2mqtt: '',
  nodered: 'node-red',
  openhab: '',
  homebridge: '',

  // Services people host, and what talks to others.
  nextcloud: '',
  seafile: 'seaf-server,seahub',
  syncthing: '',
  gitea: '',
  forgejo: '',
  gitlab: 'gitlab-runner,gitaly',
  uptimekuma: 'uptime-kuma,kuma',
  grafana: 'grafana-server,loki,promtail',
  prometheus: 'node_exporter,node-exporter,alertmanager,blackbox_exporter',
  netdata: '',
  sentry: '',
  plausibleanalytics: 'plausible',
  ntfy: '',
  bitwarden: '',
  vaultwarden: '',
  '1password': 'onepassword,1password-browsersupport,1password-cli',
  keepassxc: '',
  authelia: '',
  authentik: '',
  pihole: 'pihole-ftl,pi-hole',
  adguard: 'adguardhome',
  wireguard: 'wg,wg-quick',
  tailscale: 'tailscaled',
  zerotier: 'zerotier-one',
  openvpn: '',
  mullvad: 'mullvad-daemon,mullvad-vpn',
  minio: '',
  paperlessngx: 'paperless',
  n8n: '',
  wordpress: '',
  ghost: '',
  mattermost: '',
  matrix: 'synapse,dendrite',
  discord: '',
  telegram: 'telegram-desktop',
  signal: 'signal-desktop',
  whatsapp: '',
  zoom: '',
  mumble: 'mumble-server,murmurd',
  thunderbird: '',
  gmail: '',
  rclone: '',
  borgbackup: 'borg,borgmatic',
  rustdesk: '',
  teamviewer: 'teamviewerd',
  cockpit: 'cockpit-ws,cockpit-bridge',
  frigate: '',
  wireshark: 'tshark,dumpcap',

  // Browsers.
  firefoxbrowser: 'firefox,firefox-bin,firefox-esr,crashhelper,pingsender',
  googlechrome: 'chrome,google-chrome,chromium,chromium-browser,chrome-headless,chrome-headless-shell,chrome_crashpad_handler,chrome-native-host',
  brave: 'brave-browser',
  vivaldi: 'vivaldi-bin',
  zenbrowser: 'zen,zen-bin',
  torbrowser: 'tor,tor-browser',

  // Desktop, terminals, editors, work.
  kde: 'ksplash,kded5,kded6,krunner,kioworker,kio,kactivitymanagerd,baloo,baloo_file,baloo_file_extractor,baloorunner,baloo_idle_monitor,konsole,dolphin,kate,kwrite,ark,spectacle,discovernotifier,kaccess,kwalletmanager,drkonqi,org_kde_powerdevil',
  kdeplasma: 'plasma,plasmashell,kwin,kwin_wayland,kwin_x11,ksmserver,startplasma-wayland,startplasma-x11,xembedsniproxy,gmenudbusmenuproxy,plasma_waitforname,plasma-browser-integration-host',
  gnome: 'gnome-shell,gnome-session,gnome-software,gdm,mutter,nautilus,tracker-miner-fs,glycin,glycin-svg,glycin-image-rs,dconf,dconf-service',
  xfce: 'xfwm4,xfdesktop,xfce4-panel,xfce4-session',
  hyprland: 'hyprpaper,hypridle,hyprlock',
  sway: 'swaybg,swayidle',
  wayland: 'xwayland,wl-copy,wl-paste',
  xdotorg: 'xorg',
  ghostty: '',
  alacritty: '',
  kitty: '',
  wezterm: 'wezterm-gui',
  tmux: '',
  gnubash: 'bash',
  zsh: '',
  starship: '',
  vim: '',
  gnuemacs: 'emacs',
  vscodium: 'codium',
  zedindustries: 'zed,zed-editor',
  jetbrains: 'jetbrains-toolbox,fsnotifier,pycharm,webstorm,goland,clion,rustrover',
  intellijidea: 'idea',
  androidstudio: 'android-studio',
  android: 'adb,emulator,netsimd,aapt,aapt2,sdkmanager,android-cli',
  obsidian: '',
  libreoffice: 'soffice,soffice.bin',
  gimp: '',
  blender: '',
  krita: '',
  kdenlive: '',
  wine: 'wineserver,wine64,wine64-preloader',
  flatpak: 'flatpak-session-helper,flatpak-portal',

  // Languages, builds, tools of developers.
  nodedotjs: 'node,nodejs,node-mainthread,node-gyp',
  bun: '',
  deno: '',
  python: 'python3,python2,pip,uv,uvicorn',
  php: 'php-fpm,php-cgi,phpsessionclean,composer',
  go: 'gopls',
  rust: 'cargo,rustc,rustdoc,rustup,rustfmt,cargo-clippy,cargo-fmt,clippy-driver,rust-lld,rust-analyzer,build_script_build,build_script_main,build-script-build,build_script_bu',
  openjdk: 'java,javac,jar,jlink,jmod,jstack,jps,jspawnhelper',
  kotlin: 'kotlinc',
  dotnet: '',
  elixir: 'iex',
  erlang: 'erl,epmd',
  lua: 'luajit',
  perl: '',
  zig: '',
  llvm: 'clang,clang++,lld,ld.lld,llvm-strip,clangd',
  cmake: '',
  gradle: 'gradlew,gradledaemon',
  apachemaven: 'mvn,maven',
  npm: 'npx',
  pnpm: '',
  yarn: '',
  vite: 'vp',
  vitest: 'vitest-watchdog',
  esbuild: '',
  turborepo: 'turbo',
  nextdotjs: 'next,next-server,next-build',
  expo: '',
  electron: '',
  typescript: 'tsc,tsserver',
  eslint: '',
  prettier: 'pretti',
  django: '',
  flask: '',
  fastapi: '',
  git: 'git-remote-http,git-remote-https,git-upload-pack,git-receive-pack,pre-commit,reference-transaction',
  github: 'gh',
  githubactions: 'runner.listener,runner.worker',
  curl: '',
  gnuprivacyguard: 'gpg,gpg-agent,gpg2,keyboxd,dirmngr',

  // Games.
  steam: 'steamwebhelper,steamos',
  lutris: '',
  retroarch: '',
  godotengine: 'godot',

  // AI.
  claude: 'claude-desktop,cowork-linux-helper',
  ollama: '',
  huggingface: '',
  pytorch: 'torchrun',
  githubcopilot: 'copilot,copilot-language-server',
  cursor: '',
  opencode: '',
  googlegemini: 'gemini',

  // Without a logo: the sign of the kind. A name that fits several kinds is in the first of Kernel,
  // Updates, Time, Monitoring, Security, Network, Storage, Hardware, Power, Mail, Virtual machine,
  // Database, Container, Shell, Screen, Sound, Bluetooth, Printing, Browser, Build, Runtime, Editor,
  // Media, Game, AI and System.
  '.kernel':
    'kthreadd,migration,irq,khugepaged,khungtaskd,kauditd,kdevtmpfs,kprobe-optimizer,ksmd,oom_reaper,pool_workqueue_release,watchdogd,psimon,krfcommd,nvidia,nvidia-modeset,nvidia-drm,nfsd,modprobe,kmod-static-nodes,systemd-modules-load,systemd-sysctl',
  '.updates':
    'apt,apt-get,aptitude,dpkg,unattended-upgrades,snapd,packagekitd,pacman,paccache,reflector,makepkg,yay,paru,archlinux-keyring-wkd-sync,dnf,dnf5,yum,rpm,zypper,apk,nix,nix-daemon',
  '.shell':
    'sh,dash,fish,busybox,screen,script,run-parts,emergency,rescue,cat,ls,cp,mv,rm,ln,sed,awk,gawk,grep,rg,ugrep,find,bfs,fd,xargs,head,tail,sort,uniq,wc,cut,tr,tee,env,file,which,dirname,basename,readlink,realpath,mktemp,cksum,md5sum,sha256sum,chmod,chown,touch,diff,nice,kill,pkill,pgrep,flock,yes,paste,split,getent,sleep,timeout,wait,jq,fzf,zoxide,tput,strings,tar,bsdtar,gzip,zstd,xz,unzip,zip,7z,rsvg-convert,utempter',
  '.system':
    'systemd,sd-pam,sd-close,user,user-runtime-dir,init,dbus,dbus-daemon,dbus-broker,dbus-broker-launch,dbus-broker-lau,dbus-run-session,busctl,systemctl,systemd-run,run0,systemd-executor,initrd-cleanup,initrd-parse-etc,initrd-switch-root,ldconfig,man-db',
  '.network':
    'networkmanager,nm-dispatcher,lldpd,networkd,systemd-networkd,systemd-network-generator,systemd-resolved,wpa_supplicant,iwd,dhcpcd,dhclient,dnsmasq,unbound,named,avahi-daemon,rpcbind,ssh,scp,sftp,sftp-server,dig,nc,ncat,ss,ip,ping,wget,aria2c,smbd,nmbd,winbindd',
  '.sound': 'pipewire,pipewire-pulse,wireplumber,pulseaudio,jackd,mpd,shairport-sync,snapserver,snapclient,librespot',
  '.screen':
    'explorer,fc-list,fc-cache,fc-match,xdg-desktop-portal,xdg-document-portal,xdg-permission-store,at-spi,at-spi-bus-launcher,at-spi2-registryd,a11y,xsettingsd,display-manager,plymouth,plymouthd,ddcutil,picom,waybar,dunst,mako,nvidia-settings,systemd-backlight',
  '.storage':
    'udisksd,udisks2,fusermount,fusermount3,fstrim,smartctl,df,du,lsblk,dd,sync,chattr,mount,umount,e2fsck,e2scrub,e2scrub_all,e2scrub_reap,fsck,btrfs,zfs,zpool,zed-zfs,mdadm,dmeventd,dm-event,lvm2-monitor,smartd,systemd-fsck,systemd-fsck-root,systemd-tmpfiles,systemd-remount-fs,systemd-repart,systemd-growfs,systemd-zram-setup,systemd-quotacheck,rsync,rsyncd,restic,kopia,backrest,timeshift,snapper,s3mock',
  '.database': 'memcached',
  '.container': 'runc,crun,tini,ryuk,bwrap,unshare,dokploy,caprover',
  '.build':
    'jenkins,make,gmake,ninja,cc,gcc,g++,cc1,cc1plus,collect2,as,ld,ar,strip,gdb,pkg-config,hermesc,napi,meson,bazel,compile,link',
  '.runtime': 'ruby,irb,bundle,puma,sidekiq,mainthread,worker,exe,dolfinx',
  '.browser': 'web content,utility process,isolated web co,privileged cont,rdd process,webextensions,forkserver,agent-browser,playwright,ms-playwright,playw',
  '.monitoring':
    'top,htop,btop,atop,atopacct,atopacctd,atop-rotate,glances,ps,free,vmstat,iostat,uptime,sar,sadc,sa1,sa2,sysstat,sysstat-collect,sysstat-rotate,sysstat-summary,vnstat,vnstatd,rasdaemon,earlyoom,systemd-oomd,journalctl,systemd-journald,systemd-journal-flush,systemd-journal-catalog-update,syslog,rsyslog,rsyslogd,syslog-ng,logrotate,coredumpctl,systemd-coredump,systemd-cored,sd-parse-elf,systemd-bsod,eu-stack,lsof,lspci,lsusb,fastfetch,neofetch,nvidia-smi,nvtop,zabbix_agentd,zabbix_server,nagios,strace,perf,crashpad_handler,crash handler',
  '.security':
    'sshd,sshd-session,sshd-auth,sshdgenkeys,ssh-agent,ssh-keygen,sudo,su,login,agetty,getty,sddm,sddm-helper,greetd,polkit,polkitd,polkit-agent-helper,polkit-agent-helper-1,polkit-kde-authentication-agent-1,polkit-kde-auth,plasma-polkit-agent,ksecretd,kwalletd5,kwalletd6,kscreenlocker_greet,kscreenlocker_worker,gnome-keyring-daemon,openssl,certbot,fail2ban,fail2ban-server,crowdsec,clamd,freshclam,firewalld,ufw,iptables,nft,nftables,auditd,audit-rules,apparmor,shadow,nslcd,sssd,systemd-logind,systemd-userdbd,systemd-userwork,systemd-userwor,systemd-userdb-load-credentials,systemd-user-sessions,systemd-tty-ask-password-agent,systemd-ask-password-console,systemd-ask-password-wall,systemd-cryptenroll-firstboot,systemd-pcrphase,systemd-tpm2-setup,systemd-random-seed',
  '.time':
    'cron,crond,anacron,atd,fcron,chronyd,chrony,ntpd,ntpsec,systemd-timesyncd,systemd-timedated,date,watch',
  '.printing': 'cups,cupsd,cups-browsed,spooler',
  '.mail': 'postfix,dovecot,exim4,sendmail,opendkim,rspamd,mailpit,mutt',
  '.vm': 'libvirtd,qemu-ga,vmware,vmware-vmx,vmtoolsd,vmware-hostd,virtqemud,virtlogd,crosvm,firecracker,systemd-machined,virt-manager',
  '.game': 'gamemoded,gamescope,minecraft,minecraftclient,bedrock_server,factorio',
  '.ai':
    't3,t3code,t3code-nightly,t3-code-nightly,t3-resource-monitor,t3-kde-snap-shot,codex,codex-linux-sandbox,codex-code-mode,codex-code-mode-host,agy,wispr-flow,wispr-flow-linux-helper,llama-server,llama-cli,lmstudio,lm-studio,comfyui,open-webui',
  '.media':
    'encoder,gst-launch-1.0,gst-plugin-scanner,mediamtx,vpx,navidrome,komga,kavita,lidarr,prowlarr,bazarr,overseerr,jellyseerr,tautulli,sabnzbd,nzbget,photoprism,sunshine,motion,motioneye,go2rtc',
  '.editor': 'nvim,neovim,inkscape,nano,micro,code,helix,hx',
  '.power':
    'upower,upowerd,power-profiles-daemon,tlp,tuned,auto-cpufreq,system76-power,thermald,powerdevil,backlighthelper,chargethresholdhelper,discretegpuhelper,nvidia-powerd,acpid,systemd-sleep,systemd-suspend,systemd-poweroff,systemd-reboot,systemd-soft-reboot,systemd-halt,systemd-kexec,systemd-hibernate-resume,systemd-hibernate-clear,systemd-battery-check',
  '.bluetooth': 'bluetooth,bluetoothd,bluez',
  '.hardware': 'udevd,udev-worker,systemd-udevd,systemd-udev-trigger,systemd-udev-settle,systemd-hwdb-update,systemd-rfkill,fwupd,fwupdmgr,initrd-udevadm-cleanup-db,irqbalance',
});

/** Kernel threads carry the number of a processor or a device. */
const KERNEL = ['kworker', 'ksoftirqd', 'kswapd', 'kcompactd', 'rcu', 'irq/', 'migration/', 'cpuhp/', 'idle_inject/', 'jbd2', 'scsi_', 'napi/', 'nvidia-modeset/', 'nvidia-drm/', 'nv_', 'uvm ', 'card0-crtc', 'card1-crtc', 'mt76-'];

/** Names that say nothing about whose they are: what they run in comes first. */
const VAGUE = /^(web content|isolated web co|privileged cont|rdd process|webextensions|utility process|forkserver|mainthread|encoder|exe|master|main|server|app|run|start|worker(-\d+)?|chrome_crashpad(_handler)?|crashpad_handle?r?|crash handler)$/i;

/** Terminals, editors and desktops start programs that are not theirs. */
const HOSTS = new Set(['ghostty', 'alacritty', 'kitty', 'wezterm', 'tmux', 'kde', 'kdeplasma', 'gnome', 'claude', 'zedindustries', 'jetbrains', 'intellijidea', 'androidstudio', 'neovim']);

let index: Map<string, string> | undefined;
/** The first 15 letters of longer names, which is all the kernel keeps. */
const cut = new Map<string, string>();

function build(): Map<string, string> {
  const all = new Map<string, string>();
  for (const [token, names] of Object.entries(table())) {
    for (const name of `${token.startsWith('.') ? '' : token},${names}`.split(',')) {
      if (!name) continue;
      all.set(name, token);
      if (name.length > 15) cut.set(name.slice(0, 15), token);
    }
  }
  return all;
}

const get = (name: string): string | undefined => (index ??= build()).get(name);

/** Each step takes more off a name. After each the name is looked up again. */
const STEPS: ((name: string) => string)[] = [
  // `dbus-:1.3-org.kde.x@0` and `(sd-pam)`.
  (name) => name.replace(/^dbus-:[\d.]+-/, '').replace(/^\((.*?)\)?$/, '$1'),
  // `tmux: client`, `runc:[1:CHILD]`, `next-server (v1`.
  (name) => name.split(/[ :]/)[0]!,
  (name) => name.replace(/\.(service|scope|socket|timer|mount)$/, ''),
  // `getty@tty1`, `app-com.google.Chrome@autostart`.
  (name) => name.replace(/@.*/, ''),
  (name) => name.replace(/^(app|flatpak|snap)[-.]/, ''),
  // A version or a hash at the end, or what a cut one leaves.
  (name) => name.replace(/(-[0-9a-f]{6,}|[-_.]v?\d+(\.\d+)*|-)$/, ''),
];

function search(name: string): string | undefined {
  let rest = name.toLowerCase();
  // Only a name as it came can have been cut.
  const exact = get(rest) ?? (rest.length === 15 ? cut.get(rest) : undefined);
  if (exact) return exact;
  if (KERNEL.some((start) => rest.startsWith(start))) return '.kernel';
  // Claude Code's program is called by its version.
  if (/^\d+\.\d+\.\d+$/.test(rest)) return 'claude';
  if (rest.startsWith('npm ')) return (rest.startsWith('npm exec ') && search(rest.split(' ')[2]!)) || 'npm';
  // An image such as `ghcr.io/owner/name:tag`, or `redis:7`.
  if (/^[^ ]*\/|^[\w.-]+:[\w.-]+$/.test(rest)) rest = rest.split('@')[0]!.split('/').pop()!.split(':')[0]!;
  for (const step of STEPS) {
    rest = step(rest);
    const found = get(rest);
    if (found) return found;
  }
  if (rest.endsWith('.sh')) return '.shell';
  if (rest.endsWith('.py')) return 'python';
  // `com.anthropic.Claude`, `org.kde.discover.notifier`.
  if (/^(com|org|io|net|dev)\.[\w-]+\./.test(rest)) {
    const parts = rest.split('.');
    return get(parts.at(-1)!) ?? get(parts[1]!);
  }
  // `pipewire-pulse` and `baloo_file_extractor` belong to what stands in front.
  while (/[-_.]/.test(rest)) {
    rest = rest.replace(/[-_.][^-_.]*$/, '');
    // Two letters are too little to tell whose it is: `x-tool` is not the X server.
    const found = rest.length > 2 ? get(rest) : undefined;
    if (found) return found;
  }
}

/** Each name is worked out once. A list draws hundreds of rows again and again. */
const seen = new Map<string, string | undefined>();

function find(name: string): string | undefined {
  if (!seen.has(name)) {
    // Kernel threads and builds make new names for as long as the app runs.
    if (seen.size > 4000) seen.clear();
    seen.set(name, search(name));
  }
  return seen.get(name);
}

/**
 * The mark of `name`: the name of a logo, or `.` and a kind of sign. `within` is the service or the
 * container that it belongs to, or for a container the name it has besides its image.
 */
export function markOf(name: string, within?: string | null, fallback: Fallback = 'program'): string {
  if (name === '+' || name === 'other' || name === 'unknown') return '.rest';
  const own = find(name);
  const vague = VAGUE.test(name);
  if (own && !vague) return own;
  const around = within ? find(within) : undefined;
  if (around && (vague || (!around.startsWith('.') && !HOSTS.has(around)))) return around;
  return own ?? `.${fallback}`;
}

/** All logos that a name can get, to show them side by side. */
export const logoNames = (): string[] => Object.keys(table()).filter((token) => !token.startsWith('.') && token !== 'pocketop');

/** For the tests: every name in the table, so that none stands there twice. */
export const listed = (): string[] =>
  Object.entries(table()).flatMap(([token, names]) => `${token.startsWith('.') ? '' : token},${names}`.split(',').filter(Boolean));
