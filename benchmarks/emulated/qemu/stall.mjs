// Exercise a deliberate scheduling pause during the 1 MiB exact pair case.
// QMP acknowledges the pause and lets us read the guest PC while it is stopped.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as sleep } from 'node:timers/promises';

const [exe, ...args] = process.argv.slice(2);
if (!exe) throw Error('Pass the QEMU executable and its arguments');
const directory = mkdtempSync(join(tmpdir(), 'glyphpack-qmp-'));
const address = join(directory, 'monitor.sock');
const child = spawn(exe, [...args, '-qmp', `unix:${address},server=on,wait=off`],
  { stdio: ['ignore', 'pipe', 'inherit'] });
const closed = once(child, 'close');
const holds = [];
let suspending;
let completed = false;

async function injectStalls() {
  const monitor = connect(address);
  monitor.setTimeout(10000, () => monitor.destroy(new Error('QMP timed out')));
  const stream = createInterface({ input: monitor });
  const messages = stream[Symbol.asyncIterator]();
  async function receive() {
    const line = await messages.next();
    assert(!line.done, 'QEMU monitor closed early');
    return JSON.parse(line.value);
  }
  async function command(execute, args = {}) {
    monitor.write(JSON.stringify({ execute, arguments: args }) + '\n');
    for (;;) {
      const reply = await receive();
      if (reply.event) continue;
      assert(Object.hasOwn(reply, 'return'), JSON.stringify(reply));
      return reply.return;
    }
  }
  async function programCounter() {
    const regs = await command('human-monitor-command', { 'command-line': 'info registers' });
    const match = /\bPC=([0-9a-f]+)/i.exec(regs);
    assert(match, 'Missing AArch64 guest program counter');
    return match[1];
  }
  try {
    assert((await receive()).QMP);
    await command('qmp_capabilities');
    for (let i = 0; i < 3; i++) {
      // Allow guest instructions to execute between distinct pauses.
      await sleep(10);
      assert(!completed, 'Guest completed before all three pauses');
      await command('stop');
      assert.equal((await command('query-status')).status, 'paused');
      const pc = await programCounter();
      const start = process.hrtime.bigint();
      await sleep(200);
      const heldMs = Number((process.hrtime.bigint() - start) / 1000000n);
      assert.equal((await command('query-status')).status, 'paused');
      assert.equal(await programCounter(), pc, 'Guest PC advanced during a pause');
      holds.push({ host_hold_ms: heldMs, guest_pc: pc });
      await command('cont');
    }
  } finally {
    stream.close();
    monitor.destroy();
  }
}

try {
  for await (const line of createInterface({ input: child.stdout })) {
    process.stdout.write(line + '\n');
    if (line.startsWith('utf8-compact,random,1048576,auto,sampled,')) {
      assert(!suspending);
      suspending = injectStalls();
      suspending.catch(() => child.kill('SIGKILL'));
    } else if (line.startsWith('pair,random,1048576,auto,exact,')) {
      completed = true;
      assert.equal(holds.length, 3, 'All pauses must precede the exact-pair result');
    }
  }
  await suspending;
  assert.deepEqual(await closed, [0, null]);
  assert(completed && holds.length === 3, 'Incomplete stall control');
  writeFileSync('stalls.json', JSON.stringify(holds, null, 2) + '\n');
} finally {
  if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
  rmSync(directory, { recursive: true, force: true });
}
