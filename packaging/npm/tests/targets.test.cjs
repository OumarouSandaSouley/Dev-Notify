'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { resolveTarget } = require('../targets.cjs');

test('maps supported operating systems and architectures', () => {
  assert.equal(resolveTarget('win32', 'x64'), 'x86_64-pc-windows-msvc');
  assert.equal(resolveTarget('linux', 'x64'), 'x86_64-unknown-linux-gnu');
  assert.equal(resolveTarget('darwin', 'arm64'), 'aarch64-apple-darwin');
  assert.equal(resolveTarget('darwin', 'x64'), 'x86_64-apple-darwin');
});

test('rejects unsupported platforms', () => {
  assert.equal(resolveTarget('win32', 'arm64'), null);
  assert.equal(resolveTarget('freebsd', 'x64'), null);
});
