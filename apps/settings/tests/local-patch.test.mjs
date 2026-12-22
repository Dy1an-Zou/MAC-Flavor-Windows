import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

test('local release refuses mixed versions and restores files on a failed start', {
  skip: process.platform !== 'win32',
}, () => {
  const path = fileURLToPath(new URL('../../../scripts/local/Test-PatchFiles.ps1', import.meta.url));
  const log = execFileSync('pwsh.exe', ['-NoLogo', '-NoProfile', '-NonInteractive', '-File', path], {
    windowsHide: true, encoding: 'utf8', timeout: 30000,
  });
  console.log(log.trim());
  assert.match(log, /MUELLE_PATCH caught=12 missed=0 unviable=0 timeout=0/);
});
