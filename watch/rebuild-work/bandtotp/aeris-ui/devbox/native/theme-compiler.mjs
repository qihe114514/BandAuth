import { spawn } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { parseThemeInput } from './theme-config.mjs';

function run(file, args, { input, env } = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(file, args, { env, stdio: ['pipe', 'pipe', 'pipe'] });
    const output = [], errors = [];
    child.stdout.on('data', (data) => output.push(data));
    child.stderr.on('data', (data) => errors.push(data));
    child.on('error', reject);
    child.stdin.on('error', (error) => { if (error.code !== 'EPIPE') reject(error); });
    child.on('close', (status) => {
      if (status === 0) resolve(Buffer.concat(output));
      else reject(new Error(Buffer.concat(errors).toString().trim() || '主题生成器运行失败。'));
    });
    child.stdin.end(input);
  });
}

export function createThemeCompiler(source, directory, target) {
  const executable = join(target, 'debug', 'aeris-theme-build' + (process.platform === 'win32' ? '.exe' : ''));
  const env = { ...process.env };
  for (const key of ['CARGO_BUILD_TARGET', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS']) delete env[key];
  let ready;
  const drafts = new Map();

  async function compile(command, settings, ...args) {
    ready ??= run(env.CARGO || 'cargo', ['build', '--quiet', '--locked',
      '--manifest-path', join(source, 'Cargo.toml'), '--target-dir', target, '-p', 'aeris-theme-build'], { env })
      .catch((error) => { ready = undefined; throw error; });
    await ready;
    return run(executable, [command, ...args], { input: JSON.stringify(settings), env });
  }

  async function render(settings) {
    const output = await mkdtemp(join(directory, 'theme-preview-'));
    try {
      await compile('compile', settings, 'preview', output);
      const manifest = JSON.parse(await readFile(join(output, 'manifest.json'), 'utf8'));
      const files = [...new Map(manifest.bitmaps.map(({ file, size }) => [file, size]))]
        .map(([file, size]) => ({ file, size }));
      const metadata = Buffer.from(JSON.stringify({ ...manifest, files }));
      const length = Buffer.alloc(4);
      length.writeUInt32LE(metadata.length);
      const contents = await Promise.all(files.map(({ file }) => readFile(join(output, file))));
      return Buffer.concat([length, metadata, ...contents]);
    } finally {
      await rm(output, { recursive: true, force: true });
    }
  }

  async function serve(request, bitmap) {
    if (request.headers['content-type']?.split(';')[0] !== 'application/json') {
      return { status: 415, error: '主题需要 JSON 格式。' };
    }
    let input = '';
    for await (const part of request) {
      input += String(part);
      if (input.length > 4096) return { status: 413, error: '主题配置过大。' };
    }
    let settings;
    try {
      settings = parseThemeInput(JSON.parse(input));
    } catch (error) {
      return { status: 400, error: error.message };
    }
    if (!bitmap) return { status: 200, data: await compile('palette', settings) };
    const key = JSON.stringify({ ...settings, colors: Object.fromEntries(Object.entries(settings.colors).sort()) });
    if (!drafts.has(key)) {
      drafts.set(key, render(settings).catch((error) => {
        drafts.delete(key);
        throw error;
      }));
      if (drafts.size > 8) drafts.delete(drafts.keys().next().value);
    }
    return { status: 200, data: await drafts.get(key) };
  }

  return { serve, invalidate() { ready = undefined; drafts.clear(); } };
}
