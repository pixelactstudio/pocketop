import assert from 'node:assert/strict';
import { test } from 'node:test';

import { ICONS } from '../ui/icons.ts';
import { logoPath } from '../ui/logos.ts';
import { listed, logoNames, markOf, SIGN_OF } from './kinds.ts';

test('every name of the table leads to a logo or to a sign that exists', () => {
  for (const name of listed()) {
    const token = markOf(name);
    if (token.startsWith('.')) assert.ok(token.slice(1) in SIGN_OF, `${name}: ${token}`);
    else assert.ok(token === 'pocketop' || logoPath(token), `${name}: ${token}`);
  }
  for (const slug of logoNames()) assert.ok(logoPath(slug), slug);
  for (const icon of Object.values(SIGN_OF)) assert.ok(ICONS[icon], icon);
});

test('no name stands in the table twice', () => {
  const names = listed().map((name) => name.toLowerCase());
  assert.deepEqual(names.filter((name, place) => names.indexOf(name) !== place), []);
});

test('other names of the same program', () => {
  for (const [name, token] of [
    ['redis-server', 'redis'],
    ['mariadbd', 'mariadb'],
    ['tailscaled.service', 'tailscale'],
    ['app-com.google.Chrome@autostart.service', 'googlechrome'],
    ['org.kde.dolphin', 'kde'],
    ['dbus-:1.3-org.kde.powerdevil.backlighthelper@0.service', '.power'],
    ['chrome-headless-shell', 'googlechrome'],
    ['zen-bin', 'zenbrowser'],
    ['(sd-pam)', '.system'],
    ['tmux: client', 'tmux'],
    ['npm exec vitest', 'vitest'],
    ['npm exec @scope/tool', 'npm'],
    ['2.1.300', 'claude'],
    ['Sonarr', 'sonarr'],
    ['pocketop_tui-3f9a1c2b', 'pocketop'],
    ['getty@tty1.service', '.security'],
    ['systemd-firstboot.service', '.system'],
    ['backup.sh', '.shell'],
  ]) assert.equal(markOf(name!), token, name);
});

test('names that the kernel cut after 15 letters or gave to its own threads', () => {
  assert.equal(markOf('next-server (v1'), 'nextdotjs');
  assert.equal(markOf('systemd-timesyn'), '.time');
  assert.equal(markOf('systemd-machine-id-commit'), '.system');
  assert.equal(markOf('kworker/0:1-events'), '.kernel');
  assert.equal(markOf('irq/61-iwlwifi'), '.kernel');
});

test('a name that fits several kinds is in the first of them', () => {
  for (const [name, token] of [
    ['systemd', '.system'],
    ['dbus-daemon', '.system'],
    ['systemd-journald', '.monitoring'],
    ['systemd-resolved', '.network'],
    ['systemd-timesyncd', '.time'],
    ['systemd-udevd', '.hardware'],
    ['smartd', '.storage'],
    ['qemu-ga', '.vm'],
    ['fwupd', '.hardware'],
    ['lldpd', '.network'],
    ['rsyslog.service', '.monitoring'],
    ['e2scrub_all.timer', '.storage'],
    ['phpsessionclean.service', 'php'],
  ]) assert.equal(markOf(name!), token, name);
});

test('a name that says nothing takes the mark of its service', () => {
  assert.equal(markOf('master', 'postfix.service'), '.mail');
  assert.equal(markOf('server', 'jellyfin.service'), 'jellyfin');
  assert.equal(markOf('master'), '.program');
});

test('the package tools of all systems are updates, and the systems keep their logos', () => {
  for (const name of ['apt-daily.service', 'dpkg', 'unattended-upgr', 'snapd', 'packagekitd', 'pacman', 'dnf-makecache.timer', 'zypper', 'apk']) {
    assert.equal(markOf(name), '.updates', name);
  }
  assert.equal(markOf('debian:13-slim'), 'debian');
  assert.equal(markOf('alpine'), 'alpinelinux');
  // A service that nobody knows and a known part of the system have two different signs.
  assert.notEqual(SIGN_OF.service, SIGN_OF.system);
});

test('images with registry and tag', () => {
  assert.equal(markOf('docker.io/library/redis:7-alpine'), 'redis');
  assert.equal(markOf('postgres:17-alpine'), 'postgresql');
  assert.equal(markOf('cgr.dev/chainguard/minio-client@sha256:0f1e'), 'minio');
  // The image says more about a container than its name, and the name more than nothing.
  assert.equal(markOf('postgres:17', 'jellyfin-db', 'container'), 'postgresql');
  assert.equal(markOf('me/own:local', 'jellyfin', 'container'), 'jellyfin');
  assert.equal(markOf('616286de6ef3', 'shop', 'container'), '.container');
});

test('what it runs in', () => {
  assert.equal(markOf('postgres', 'shop'), 'postgresql');
  assert.equal(markOf('worker', 'nginx.service'), 'nginx');
  assert.equal(markOf('MainThread', 'firefox'), 'firefoxbrowser');
  assert.equal(markOf('MainThread'), '.runtime');
  // A terminal runs programs that are not its own.
  assert.equal(markOf('mine', 'ghostty-surface-transient'), '.program');
  assert.equal(markOf('mine', 'x-tool.service'), '.program');
});

test('what nobody knows', () => {
  assert.equal(markOf('mine'), '.program');
  assert.equal(markOf('mine', null, 'service'), '.service');
  assert.equal(markOf('shop', null, 'container'), '.container');
  assert.equal(markOf('root', null, 'user'), '.user');
  assert.equal(markOf('+'), '.rest');
  assert.equal(markOf('constructor'), '.program');
});
