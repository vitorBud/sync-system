// Prepara a assinatura dos instaladores, só quando os segredos existem no repositório.
// Sem nenhum segredo, a publicação segue como antes. Com parte deles, ela para: publicar sem
// assinatura por engano seria pior do que não publicar. Como configurar: docs/ASSINATURA.md
import { execFileSync } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export const secrets = {
  macos: ['APPLE_CERTIFICATE', 'APPLE_CERTIFICATE_PASSWORD', 'APPLE_API_ISSUER', 'APPLE_API_KEY', 'APPLE_API_KEY_P8'],
  esigner: ['ESIGNER_USERNAME', 'ESIGNER_PASSWORD', 'ESIGNER_CREDENTIAL_ID', 'ESIGNER_TOTP_SECRET'],
  azure: ['AZURE_CLIENT_ID', 'AZURE_CLIENT_SECRET', 'AZURE_TENANT_ID', 'AZURE_SIGNING_ENDPOINT', 'AZURE_SIGNING_ACCOUNT', 'AZURE_SIGNING_PROFILE'],
};

/** `true` com todos os segredos, `false` com nenhum. */
export function complete(names, env) {
  const missing = names.filter(name => !env[name]?.trim());
  if (missing.length === names.length) return false;
  if (missing.length) throw new Error(`Assinatura pela metade. Falta: ${missing.join(', ')}.`);
  return true;
}

export function windowsProvider(env) {
  const [esigner, azure] = [complete(secrets.esigner, env), complete(secrets.azure, env)];
  if (esigner && azure) throw new Error('Há dois serviços de assinatura para o Windows. Deixe os segredos de um só.');
  return esigner ? 'esigner' : azure ? 'azure' : null;
}

// Versão fixa, com o resumo conferido. O pacote com o Java dentro não é necessário no GitHub.
const tool = {
  url: 'https://github.com/SSLcom/CodeSignTool/releases/download/v1.3.2/CodeSignTool-v1.3.2.zip',
  sha256: 'f14b1e1ef14bfa1fd00279c363aab0debbf5dcfba0e4bcdce5d22bb771de0e3a',
  jar: 'jar/code_sign_tool-1.3.2.jar',
};

/** O comando que o Tauri chama para cada arquivo. `%1` é o arquivo. */
export function windowsConfig(provider, env, script) {
  const signCommand = provider === 'azure'
    ? { cmd: 'artifact-signing-cli', args: ['-e', env.AZURE_SIGNING_ENDPOINT, '-a', env.AZURE_SIGNING_ACCOUNT, '-c', env.AZURE_SIGNING_PROFILE, '-d', 'Sync System', '%1'] }
    : { cmd: 'node', args: [script, 'sign', '%1'] };
  return { bundle: { windows: { signCommand } } };
}

export function esignerArguments(env, file) {
  return ['-jar', join(env.SYNC_SIGN_TOOL, tool.jar), 'sign', `-username=${env.ESIGNER_USERNAME}`, `-password=${env.ESIGNER_PASSWORD}`,
    `-credential_id=${env.ESIGNER_CREDENTIAL_ID}`, `-totp_secret=${env.ESIGNER_TOTP_SECRET}`, `-input_file_path=${resolve(file)}`, '-override=true'];
}

/** Formato do GitHub para valores com várias linhas. */
export const assignment = (name, value, mark = `fim-${randomUUID()}`) => `${name}<<${mark}\n${value}\n${mark}\n`;

async function main([task, file], env) {
  const output = values => appendFileSync(env.GITHUB_OUTPUT, Object.entries(values).map(([name, value]) => assignment(name, value)).join(''));
  const folder = join(env.RUNNER_TEMP ?? '', 'sync-signing');
  if (task === 'macos') {
    const signed = complete(secrets.macos, env);
    if (signed) {
      mkdirSync(folder, { recursive: true, mode: 0o700 });
      const key = join(folder, `AuthKey_${env.APPLE_API_KEY}.p8`);
      writeFileSync(key, env.APPLE_API_KEY_P8.trim() + '\n', { mode: 0o600 });
      // O Tauri recusa um certificado que não seja deste tipo.
      const values = { APPLE_SIGNING_IDENTITY: 'Developer ID Application', APPLE_CERTIFICATE: env.APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD: env.APPLE_CERTIFICATE_PASSWORD,
        APPLE_API_ISSUER: env.APPLE_API_ISSUER, APPLE_API_KEY: env.APPLE_API_KEY, APPLE_API_KEY_PATH: key };
      appendFileSync(env.GITHUB_ENV, Object.entries(values).map(([name, value]) => assignment(name, value)).join(''));
    }
    output({ signed: String(signed) });
  } else if (task === 'windows') {
    const provider = windowsProvider(env);
    let args = '';
    if (provider) {
      mkdirSync(folder, { recursive: true });
      if (provider === 'esigner') {
        const response = await fetch(tool.url);
        if (!response.ok) throw new Error(`Não foi possível baixar o programa de assinatura: ${response.status}.`);
        const bytes = Buffer.from(await response.arrayBuffer());
        if (createHash('sha256').update(bytes).digest('hex') !== tool.sha256) throw new Error('O programa de assinatura não é o esperado.');
        const zip = join(folder, 'tool.zip');
        writeFileSync(zip, bytes);
        execFileSync('tar', ['-xf', zip, '-C', folder]);
      }
      const config = join(folder, 'tauri.sign.json');
      writeFileSync(config, JSON.stringify(windowsConfig(provider, env, resolve('scripts/signing.mjs'))));
      args = `--config ${config.replaceAll('\\', '/')}`;
    }
    output({ signed: String(!!provider), provider: provider ?? '', args, tool: folder });
  } else if (task === 'sign') {
    // Só o resultado: a saída do programa poderia repetir a conta. O workflow confere a assinatura depois.
    try { execFileSync('java', esignerArguments(env, file), { cwd: env.SYNC_SIGN_TOOL, stdio: 'ignore' }); }
    catch { throw new Error('O serviço de assinatura recusou um arquivo.'); }
  } else throw new Error('Use macos, windows ou sign.');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main(process.argv.slice(2), process.env).catch(error => { console.error(error.message); process.exitCode = 1; });
}
