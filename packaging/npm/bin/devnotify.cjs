#!/usr/bin/env node
'use strict';

const { spawnSync } = require('node:child_process');
const path = require('node:path');
const { resolveTarget } = require('../targets.cjs');

const target = resolveTarget(process.platform, process.arch);
if (!target) {
  console.error(`DevNotify does not support ${process.platform}-${process.arch}.`);
  process.exit(1);
}

const binary = path.join(__dirname, '..', 'vendor', target,
  process.platform === 'win32' ? 'devnotify.exe' : 'devnotify');
const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  console.error(`Could not start DevNotify: ${result.error.message}`);
  process.exit(1);
}
if (result.signal && process.platform !== 'win32') {
  process.kill(process.pid, result.signal);
} else {
  process.exit(result.status === null ? 1 : result.status);
}
