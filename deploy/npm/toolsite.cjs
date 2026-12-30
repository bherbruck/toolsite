#!/usr/bin/env node
// The matching native CLI ships inside the package. No installation hooks.
const { spawnSync } = require('node:child_process');
const path = require('node:path');
const exe = process.platform === 'win32' ? 'toolsite.exe' : 'toolsite';
const result = spawnSync(path.join(__dirname, exe), process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  console.error(result.error.message);
  process.exitCode = 1;
} else if (result.signal) {
  process.kill(process.pid, result.signal);
} else {
  process.exitCode = result.status;
}
