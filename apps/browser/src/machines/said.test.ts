import assert from 'node:assert/strict';
import test from 'node:test';

import { addProblem, copyIdCommand, linkProblem, pairCommand } from './said.ts';

test('rights go into the command, and need an administrator', () => {
  assert.equal(pairCommand({}, 'Linux'), 'pocketop pair');
  assert.equal(pairCommand({ logs: false }, 'macOS'), 'pocketop pair');
  assert.equal(pairCommand({ logs: true, kill: true }, 'Linux'), 'sudo pocketop pair --allow-kill --allow-logs');
  assert.equal(pairCommand({ settings: true }, 'Windows'), 'pocketop pair --allow-settings');
  assert.equal(pairCommand({ invite: true }, 'Linux'), 'sudo pocketop pair --allow-invite');
});

test('a link is checked in words for a browser', () => {
  const link = `pocketop://pair?v=1&h=192.0.2.1:7677&f=${'a'.repeat(43)}&c=${'b'.repeat(22)}&n=box`;
  assert.equal(linkProblem(link), null);
  assert.match(linkProblem('https://example.com')!, /not a Pocketop pairing link/);
  assert.doesNotMatch(linkProblem(link.replace(/&c=b+/, ''))!, /QR/);
  assert.match(linkProblem(link.replace('v=1', 'v=3'))!, /this computer/);
  const two = `pocketop://pair?v=2&m=${'a'.repeat(43)},${'b'.repeat(22)},192.0.2.1:7677,box&m=${'c'.repeat(43)},${'d'.repeat(22)},192.0.2.2:7677,atlas`;
  assert.equal(linkProblem(two), null);
});

test('each error of the server has its own words', () => {
  const errors = ['link', 'offline', 'code', 'certificate', 'limit', 'version', 'state', 'network', 'failed', 'stranger', 'destination'];
  const said = errors.map((error) => addProblem(error, 'box', '192.0.2.1:7677'));
  assert.equal(new Set(said.map(({ title }) => title)).size, errors.length);
  assert.deepEqual(
    errors.filter((_, i) => said[i]!.isDanger),
    ['certificate'],
  );
  assert.deepEqual(addProblem('anything else', 'box', ''), addProblem('failed', 'box', ''));
});

test('the command for a key takes the port apart, and no shell reads a name as more', () => {
  assert.equal(copyIdCommand('carbon'), 'ssh-copy-id carbon');
  assert.equal(copyIdCommand('me@box:2222'), 'ssh-copy-id -p 2222 me@box');
  assert.equal(copyIdCommand('a;rm -rf x'), "ssh-copy-id 'a;rm -rf x'");
});
