'use strict';

const targets = {
  'win32-x64': 'x86_64-pc-windows-msvc',
  'linux-x64': 'x86_64-unknown-linux-gnu',
  'darwin-arm64': 'aarch64-apple-darwin',
  'darwin-x64': 'x86_64-apple-darwin',
};

function resolveTarget(platform, arch) {
  return targets[`${platform}-${arch}`] || null;
}

module.exports = { resolveTarget };
