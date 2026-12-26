import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { esignerArguments, secrets, windowsConfig, windowsProvider } from './signing.mjs';

const script = fileURLToPath(new URL('signing.mjs', import.meta.url));
const filled = names => Object.fromEntries(names.map(name => [name, `valor-${name}`]));

function run(task, env) {
  const folder = mkdtempSync(join(tmpdir(), 'sync-signing-'));
  const [output, exported] = [join(folder, 'output'), join(folder, 'env')];
  writeFileSync(output, ''); writeFileSync(exported, '');
  const { status, stderr, stdout } = spawnSync(process.execPath, [script, task], { encoding: 'utf8', env: { PATH: process.env.PATH, RUNNER_TEMP: folder, GITHUB_OUTPUT: output, GITHUB_ENV: exported, ...env } });
  const key = join(folder, 'sync-signing', 'AuthKey_valor-APPLE_API_KEY.p8');
  const result = { status, printed: stdout + stderr, output: readFileSync(output, 'utf8'), exported: readFileSync(exported, 'utf8'), mode: statSync(key, { throwIfNoEntry: false })?.mode };
  rmSync(folder, { recursive: true });
  return result;
}

test('without secrets a release stays unsigned and nothing is exported', () => {
  for (const task of ['macos', 'windows']) {
    const { status, output, exported } = run(task, { APPLE_CERTIFICATE: '', ESIGNER_USERNAME: '' });
    assert.equal(status, 0);
    assert.match(output, /signed<<.+\nfalse\n/);
    assert.equal(exported, '');
  }
});

test('an incomplete set of secrets stops the release and names only what is missing', () => {
  const { status, printed, exported } = run('macos', { ...filled(secrets.macos), APPLE_API_ISSUER: ' ' });
  assert.equal(status, 1);
  assert.match(printed, /Falta: APPLE_API_ISSUER\./);
  assert.doesNotMatch(printed, /valor-/);
  assert.equal(exported, '');
  assert.throws(() => windowsProvider({ ESIGNER_USERNAME: 'a' }), /ESIGNER_PASSWORD/);
  assert.throws(() => windowsProvider({ ...filled(secrets.esigner), ...filled(secrets.azure) }), /dois serviços/);
});

test('with every secret the Mac build is signed and the key file is private', () => {
  const { status, printed, output, exported, mode } = run('macos', filled(secrets.macos));
  assert.equal(status, 0);
  assert.match(output, /\ntrue\n/);
  assert.match(exported, /APPLE_SIGNING_IDENTITY<<.+\nDeveloper ID Application\n/);
  assert.doesNotMatch(printed, /valor-/);
  if (process.platform !== 'win32') assert.equal(mode & 0o777, 0o600);
});

test('no secret reaches the configuration file, and the file to sign is always passed', () => {
  const azure = windowsConfig('azure', filled(secrets.azure), script).bundle.windows.signCommand;
  assert.equal(azure.args.at(-1), '%1');
  assert.doesNotMatch(JSON.stringify(azure), /CLIENT_SECRET/);
  const esigner = windowsConfig('esigner', filled(secrets.esigner), script);
  assert.deepEqual(esigner.bundle.windows.signCommand, { cmd: 'node', args: [script, 'sign', '%1'] });
  assert.ok(esignerArguments({ ...filled(secrets.esigner), SYNC_SIGN_TOOL: 'x' }, 'app.exe').at(-2).endsWith('app.exe'));
});
