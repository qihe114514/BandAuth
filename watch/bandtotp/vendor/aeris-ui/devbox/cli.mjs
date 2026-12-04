// 管理项目场景、WASM 构建及本地预览服务。

import { spawn, spawnSync } from 'node:child_process';
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { createHash, randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { createServer as createHttpServer } from 'node:http';
import { homedir, tmpdir } from 'node:os';
import { dirname, extname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';
import { parse } from 'smol-toml';
import { createFavicon } from './native/favicon.mjs';
import { embedDisplays, loadDisplayProfiles, selectDisplayProfiles } from './native/devices.mjs';
import { readThemeConfig, saveThemeConfig } from './native/theme-config.mjs';
import { createThemeCompiler } from './native/theme-compiler.mjs';

import { buildDiagnostics, cargoLine, compilerLine, frameAround, lockedDependencies, normalizeLocation,
  reachablePackages, sourceCatalog } from './diagnostics.mjs';

const root = fileURLToPath(new URL('.', import.meta.url));
if (process.argv.includes('--help')) {
  console.log('用法：cargo aeris-devbox [aeris.config.toml | --demo]\n      cargo aeris-devbox agent --help');
  process.exit(0);
}
const [, , entry, action, configArg] = process.argv;
if (entry === 'agent' && action === 'install-browser') {
  const playwright = fileURLToPath(new URL('./node_modules/playwright/cli.js', import.meta.url));
  const result = spawnSync(process.execPath, [playwright, 'install', 'chromium', '--only-shell'], { stdio: 'inherit' });
  if (result.error) console.error(result.error.message);
  process.exit(result.status ?? 1);
}
const agentMode = entry === 'agent' && action === 'serve';
const configInput = agentMode ? configArg : entry;
const demo = configInput === '--demo';
const aerisRoot = resolve(process.env.AERIS_DEVBOX_SOURCE_ROOT ?? resolve(root, '..'));
const defaultConfig = 'aeris.config.toml';
const configPath = demo
  ? resolve(process.env.AERIS_GALLERY_DEVBOX_CONFIG ?? join(aerisRoot, 'examples/gallery', defaultConfig))
  : resolve(configInput ?? (!existsSync(defaultConfig) && existsSync('devbox.json')
    ? 'devbox.json' : defaultConfig));
const project = resolve(configPath, '..');
const renderFavicon = createFavicon(join(root, 'web/assets'), project, demo);
const profiles = loadDisplayProfiles(aerisRoot);
const cacheParents = [resolve(aerisRoot, '..'), project, resolve(project, '..'), resolve(project, '../..'), resolve(project, '../../..')];
const toolCache = (leaf, marker) => cacheParents.map((parent) => resolve(parent, leaf))
  .find((directory) => existsSync(join(directory, marker)));
const defaultCache = toolCache('.cache/aeris-devbox', 'lvgl/lvgl.h')
  ?? toolCache('.cache/aeris-gallery-web', 'lvgl/lvgl.h')
  ?? resolve(project, '.cache/aeris-devbox');
const bundledTools = resolve(defaultCache, 'emsdk/upstream/emscripten');
function readToml(path) {
  try { return parse(readFileSync(path, 'utf8')); } catch { return undefined; }
}

const devboxPackage = readToml(join(aerisRoot, 'crates/cargo-aeris-devbox/Cargo.toml'))?.package;
const devboxVersion = devboxPackage?.version?.workspace
  ? readToml(join(aerisRoot, 'Cargo.toml'))?.workspace?.package?.version
  : devboxPackage?.version;
const existingRust = toolCache('.toolchain', 'rustup');
const target = 'wasm32-unknown-emscripten';
const agentDirectory = mkdtempSync(join(realpathSync(tmpdir()), 'aeris-devbox-'));
// Vite can exit directly on SIGTERM in workbench mode.
if (!agentMode) process.once('exit', () => rmSync(agentDirectory, { recursive: true, force: true }));
const buildRoot = agentMode ? agentDirectory : resolve(project, 'target/aeris-devbox');
const compileTheme = createThemeCompiler(aerisRoot, agentDirectory, join(buildRoot, 'theme-compiler'));
const cargoTarget = join(buildRoot, 'cargo');
const native = join(buildRoot, 'native');
const preview = join(buildRoot, 'preview.html');
// Keep the storage namespace when an app migrates its default config.
const storagePath = configPath === join(project, defaultConfig) ? join(project, 'devbox.json') : configPath;
const storageId = createHash('sha256').update(storagePath).digest('hex').slice(0, 16);
const hiddenSourceNames = new Set(['target', 'node_modules', 'dist', 'build', 'vendor', 'Cargo.lock', 'pnpm-lock.yaml', 'package-lock.json', 'yarn.lock']);
const sourceExtensions = new Set(['.rs', '.toml', '.c', '.h', '.cc', '.cpp', '.hpp', '.s', '.ld', '.ts', '.tsx', '.js', '.jsx',
  '.mjs', '.cjs', '.css', '.html', '.svg', '.json', '.yaml', '.yml', '.md', '.mdx', '.txt', '.sh', '.py']);
const maxSourceBytes = 1024 * 1024;

function visibleSourceName(name) {
  return !name.startsWith('.') && !hiddenSourceNames.has(name) && !/[\\:\x00-\x1f]/.test(name);
}

function sourceFileName(name) {
  return visibleSourceName(name) && (name === 'Makefile' || sourceExtensions.has(extname(name).toLowerCase()));
}

function sourcePath(base, path) {
  if (path && path.split('/').some((part) => !part || !visibleSourceName(part))) return;
  const absolute = resolve(base, path);
  const local = relative(base, absolute);
  if (local === '..' || local.startsWith('..' + sep) || isAbsolute(local)) return;
  try {
    if (realpathSync(absolute) === absolute) return absolute;
  } catch (error) {
    if (error.code !== 'ENOENT' && error.code !== 'ENOTDIR') throw error;
  }
}

function configuredSource(settings, sourceRoot, sceneId) {
  const path = settings.scenes?.find(({ id }) => id === sceneId)?.source ?? settings.source;
  return path && relative(sourceRoot, resolve(project, path)).split(sep).join('/');
}

function serveSource(url, res) {
  const json = (data) => {
    res.setHeader('Content-Type', 'application/json; charset=utf-8');
    res.end(JSON.stringify(data));
  };
  const finish = (status) => { res.statusCode = status; res.end(); };
  const selected = sourceRoots.find(({ id }) => id === (url.searchParams.get('root') ?? 'app'));
  if (!selected) return finish(404);
  const sourceRoot = selected.directory;
  const initialSource = () => selected.app ? configuredSource(sourceSettings, dirname(sourceManifest), url.searchParams.get('scene')) : undefined;
  if (url.searchParams.has('directory')) {
    const directory = url.searchParams.get('directory');
    const absolute = sourcePath(sourceRoot, directory);
    if (!absolute || !statSync(absolute).isDirectory()) return finish(404);
    const entries = readdirSync(absolute, { withFileTypes: true })
      .filter((entry) => entry.isDirectory() ? visibleSourceName(entry.name) : entry.isFile() && sourceFileName(entry.name))
      .map((entry) => ({ name: entry.name, directory: entry.isDirectory() }));
    entries.sort((a, b) => Number(b.directory) - Number(a.directory) || a.name.localeCompare(b.name));
    const initial = directory === '' ? initialSource() : undefined;
    return json({ entries, initial: initial && sourceFileName(initial.split('/').at(-1)) && sourcePath(sourceRoot, initial) ? initial : undefined });
  }
  const file = url.searchParams.get('file') ?? initialSource();
  const result = readSource(sourceRoot, file);
  return result.status === 200 ? json({ name: file, text: result.text }) : finish(result.status);
}

function readSource(base, file) {
  if (!file || !sourceFileName(file.split('/').at(-1))) return { status: 404 };
  try {
    const absolute = sourcePath(base, file);
    if (!absolute) return { status: 404 };
    const info = statSync(absolute);
    if (!info.isFile()) return { status: 404 };
    if (info.size > maxSourceBytes) return { status: 413 };
    const bytes = readFileSync(absolute);
    if (bytes.length > maxSourceBytes) return { status: 413 };
    if (bytes.includes(0)) return { status: 415 };
    try { return { status: 200, text: new TextDecoder('utf-8', { fatal: true }).decode(bytes) }; }
    catch { return { status: 415 }; }
  } catch (error) {
    if (error.code === 'ENOENT' || error.code === 'ENOTDIR') return { status: 404 };
    throw error;
  }
}

function resolveSource(file, options) {
  return normalizeLocation(file, {
    roots: sourceRoots,
    readSource(base, path) {
      try { return readSource(base, path).text; } catch { return undefined; }
    },
    ...options,
  });
}

const resourceExtensions = new Set(['.png', '.jpg', '.jpeg', '.webp', '.gif', '.svg', '.bmp', '.ico', '.bin',
  '.font', '.ttf', '.otf', '.woff', '.woff2']);
const maxResourceBytes = 16 * 1024 * 1024;
const maxResourceEntries = 2000;

function resourceFile(name) {
  return visibleSourceName(name) && (name.toLowerCase().endsWith('.bin.lz4') || resourceExtensions.has(extname(name).toLowerCase()));
}

function serveResources(url, res) {
  const settings = config();
  const roots = {
    project: realpathSync(dirname(resolve(project, settings.manifest))),
    library: realpathSync(join(aerisRoot, 'crates/aeris-ui')),
  };
  const file = url.searchParams.get('file');
  if (file !== null) {
    const scope = url.searchParams.get('scope');
    const base = scope === 'project' || scope === 'library' ? roots[scope] : undefined;
    const path = base && resourceFile(file.split('/').at(-1)) ? sourcePath(base, file) : undefined;
    const info = path && statSync(path, { throwIfNoEntry: false });
    if (!info || (scope === 'library' && !/^(assets|fonts)\//.test(file)) || !info.isFile()) {
      res.writeHead(404).end();
      return;
    }
    const limit = extname(file).toLowerCase() === '.bin' ? 2 * maxResourceBytes + 12 : maxResourceBytes;
    if (info.size > limit) {
      res.writeHead(413).end();
      return;
    }
    res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'X-Content-Type-Options': 'nosniff' }).end(readFileSync(path));
    return;
  }

  const entries = [];
  let truncated = false;
  function scan(scope, base, directory) {
    const path = sourcePath(base, directory);
    if (!path || !statSync(path).isDirectory()) return;
    for (const entry of readdirSync(path, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      if (entries.length === maxResourceEntries) {
        truncated = true;
        return;
      }
      const child = directory ? directory + '/' + entry.name : entry.name;
      if (entry.isDirectory() && visibleSourceName(entry.name)) scan(scope, base, child);
      else if (entry.isFile() && resourceFile(entry.name)) {
        const absolute = sourcePath(base, child);
        if (absolute) entries.push({ scope, path: child, size: statSync(absolute).size });
      }
    }
  }
  scan('project', roots.project, '');
  for (const directory of ['assets', 'fonts']) scan('library', roots.library, directory);
  res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' }).end(JSON.stringify({
    entries, truncated, theme: readThemeConfig(configPath),
  }));
}

function config() {
  if (demo && !existsSync(configPath)) {
    throw new Error('找不到库内 examples/gallery/aeris.config.toml。请检查 Aeris UI 源码，或设置 AERIS_GALLERY_DEVBOX_CONFIG。');
  }
  const source = readFileSync(configPath, 'utf8');
  const data = extname(configPath) === '.json' ? JSON.parse(source) : parse(source).devbox;
  for (const key of ['agent_cli', 'mcp', 'hot_reload', 'auto_refresh']) {
    if (data?.[key] !== undefined && typeof data[key] !== 'boolean') {
      throw new Error(key + ' 需要设置为 true 或 false。');
    }
  }
  if (!data || typeof data.title !== 'string' || !data.title.trim()
      || typeof data.manifest !== 'string' || !data.manifest.trim()
      || (data.icon !== undefined && (typeof data.icon !== 'string' || !data.icon.trim()))
      || (data.source !== undefined && typeof data.source !== 'string')
      || (data.scenes !== undefined && (!Array.isArray(data.scenes) || !data.scenes.length
        || data.scenes.some((scene) => typeof scene?.id !== 'string' || !/^[a-z0-9][a-z0-9_-]{0,126}$/.test(scene.id)
          || typeof scene.title !== 'string' || !scene.title.trim()
          || (scene.source !== undefined && typeof scene.source !== 'string'))
        || new Set(data.scenes.map(({ id }) => id)).size !== data.scenes.length))
      || (data.features !== undefined && (!Array.isArray(data.features) || data.features.some((feature) => typeof feature !== 'string')))
      || (data.watch !== undefined && (!Array.isArray(data.watch) || data.watch.some((path) => typeof path !== 'string')))) {
    throw new Error('DevBox 配置需要 title 和 manifest，场景使用唯一的 id 和 title。');
  }
  selectDisplayProfiles(profiles, data.devices);
  return data;
}

function resolveTools() {
  const lvgl = resolve(process.env.LVGL_DIR ?? join(defaultCache, 'lvgl'));
  if (!existsSync(join(lvgl, 'lvgl.h'))) {
    throw new Error('请将 LVGL_DIR 指向 LVGL v9.4.0 的源码目录。');
  }
  const emcc = process.env.EMCC ?? (existsSync(join(bundledTools, 'emcc')) ? join(bundledTools, 'emcc') : 'emcc');
  const emar = process.env.EMAR ?? (emcc.includes(sep) ? resolve(emcc, '../emar') : 'emar');
  const env = { ...process.env };
  if (emcc === join(bundledTools, 'emcc') && !env.EMSDK_CONFIG) {
    env.EMSDK_CONFIG = join(defaultCache, 'emsdk/.emscripten');
  }
  const useBundledRustup = existingRust && (!env.RUSTUP_HOME || resolve(env.RUSTUP_HOME) === join(homedir(), '.rustup'));
  if (useBundledRustup) env.RUSTUP_HOME = join(existingRust, 'rustup');
  if (!env.CARGO_HOME && existingRust && existsSync(join(existingRust, 'cargo'))) env.CARGO_HOME = join(existingRust, 'cargo');
  // Cargo subcommands can inherit an absolute Cargo binary from a different toolchain.
  // Use the rustup proxy when selecting the bundled toolchain.
  const cargo = useBundledRustup && env.CARGO?.split(sep).includes('toolchains') ? 'cargo' : env.CARGO ?? 'cargo';
  // 预览使用自己的目标目录和链接配置，允许从固件项目的根目录启动。
  delete env.CARGO_ENCODED_RUSTFLAGS;
  delete env.RUSTFLAGS;
  const info = spawnSync(emcc, ['--version'], { env, encoding: 'utf8' });
  if (info.status !== 0) throw new Error('请激活 Emscripten SDK 4.0.20，或设置 EMCC 和 EMAR。');
  const compiler = createHash('sha256').update(JSON.stringify([emcc, emar, lvgl, info.stdout, env.EMSDK_CONFIG])).digest('hex').slice(0, 12);
  return { lvgl, emcc, emar, env, cargo, compiler, emscripten: info.stdout.split('\n')[0].match(/\b\d+\.\d+\.\d+\b/)?.[0] };
}

let child;
let stopped = false;
let server;
let httpServer;
let agent;
let buildStatus = existsSync(preview) ? 'ready' : 'building';
let history = [];
let buildId = 0;
let publishedBuildId = null;
let queuedBuildId = null;
let queuedClean = false;
let queuedRefresh = false;
let agentReady = false;
let active = false;
let debounce;
let publishedProject;
const serverSessionId = randomUUID();
let lastDiagnostics = buildDiagnostics(0).finish(true);
let diagnosticVersions = {};
let publishedRefresh = false;
let sourceRoots = [];
let sourceSettings;
let sourceManifest;
let sourceWorkspace;
let sourcePackages = new Map();

function setSourceSettings(settings) {
  sourceSettings = settings;
  const manifest = resolve(project, settings.manifest);
  if (sourceManifest === manifest) return;
  sourceManifest = manifest;
  diagnosticVersions = {};
  sourceWorkspace = dirname(manifest);
  sourcePackages = new Map();
  let directory = sourceWorkspace;
  try { directory = realpathSync(directory); } catch { /* missing manifest directory */ }
  sourceRoots = [{ id: 'app', label: settings.title, app: true, directory, alias: sourceWorkspace }];
  sourceWorkspace = directory;
}


function projectContext(settings) {
  return {
    title: settings.title,
    scenes: (settings.scenes ?? []).map(({ id, title }) => ({ id, title })),
    devices: selectDisplayProfiles(profiles, settings.devices),
    isolatedStorage: settings.devices !== undefined,
  };
}

function settingsDefaults(settings) {
  return {
    cli: agentMode || (settings.agent_cli ?? false),
    mcp: settings.mcp ?? false,
    hotReload: settings.hot_reload ?? true,
    autoRefresh: settings.auto_refresh ?? true,
  };
}

function projectInfo(settings) {
  const canopus = settings.manifest && readToml(resolve(project, settings.manifest, '../Canopus.toml'));
  const theme = readThemeConfig(configPath);
  return {
    ...projectContext(settings),
    theme: theme && { style: theme.style, accentButtonTone: theme.accentButtonTone, colors: theme.colors },
    app: {
      id: canopus?.native_app?.app_id ?? canopus?.module?.id,
      module: canopus?.module?.id,
      version: canopus?.module?.version,
      versionCode: canopus?.module?.version_code,
      abi: canopus?.module?.canopus_abi,
      targets: canopus?.targets?.include,
    },
    tools: { devbox: devboxVersion },
  };
}

function dependencyInfo(metadata, rootPackage) {
  return reachablePackages(metadata, rootPackage)
    .filter(({ name }) => ['canopus-sdk', 'canopus-runtime', 'canopus-abi', 'aeris-ui'].includes(name))
    .map(({ name, version, source }) => ({ name, version, revision: source?.match(/#([a-f0-9]{7,})$/i)?.[1], local: !source }));
}

function diagnosticDependencyVersions(metadata, rootPackage, dependencies) {
  function versions(packages, names) {
    for (const name of names) {
      const matches = packages.filter((item) => item.name === name).map(({ version }) => version);
      if (matches.length) return [...new Set(matches)].join(' / ');
    }
  }
  const sdk = ['canopus-sdk', 'canopus-runtime', 'canopus-abi'];
  // Canopus is often a native-only dependency and therefore absent from the WASM metadata.
  const canopus = versions(dependencies, sdk) ?? versions(
    lockedDependencies(readToml(join(metadata.workspace_root, 'Cargo.lock'))?.package ?? [], rootPackage), sdk);
  return { canopus, aerisUi: versions(dependencies, ['aeris-ui']) };
}

function agentBuildState() {
  const { title, scenes, devices } = publishedProject;
  return {
    title, scenes, devices,
    state: queuedBuildId !== null ? 'queued' : publishedBuildId === null && buildStatus === 'ready' ? 'building' : buildStatus,
    buildId,
    publishedBuildId,
    queuedBuildId,
  };
}

function log(level, text) {
  const entry = { level, text };
  history = [...history.slice(-499), entry];
  agent?.log('build', buildId, undefined, level, text);
  server?.ws.send('aeris:log', entry);
  process.stderr.write(text);
}

function updateStatus(status, refresh = false) {
  buildStatus = status;
  server?.ws.send('aeris:build', { status, refresh, publishedBuildId, ...diagnosticsState() });
}

function diagnosticsState() {
  return { serverSessionId, buildId, diagnostics: lastDiagnostics, publishedRefresh,
    diagnosticProject: { title: sourceSettings?.title, ...diagnosticVersions },
    sourceRoots: sourceRoots.map(({ id, label, app }) => ({ id, label, app })) };
}

async function run(command, args, options, capture = false, output = (line) => log('log', line + '\n')) {
  if (stopped) throw new Error('DevBox 已退出。');
  return new Promise((done, fail) => {
    let stdout = '';
    const process = spawn(command, args, {
      ...options, detached: globalThis.process.platform !== 'win32', stdio: ['ignore', 'pipe', 'pipe'],
    });
    child = process;
    if (capture) {
      process.stdout.setEncoding('utf8');
      process.stdout.on('data', (chunk) => { stdout += chunk; });
    } else {
      createInterface({ input: process.stdout, crlfDelay: Infinity }).on('line', (line) => output(line, 'stdout'));
    }
    createInterface({ input: process.stderr, crlfDelay: Infinity }).on('line', (line) => output(line, 'stderr'));
    process.once('error', fail);
    process.once('close', (code) => {
      if (child === process) child = undefined;
      if (code === 0) done(stdout);
      else fail(new Error(command + ' 构建失败。'));
    });
  });
}

const watcherPaths = new Set([configPath, join(aerisRoot, 'crates'), join(root, 'native')]);
function watch(paths) {
  paths.forEach((path) => watcherPaths.add(path));
  server?.watcher.add(paths);
}

async function build(diagnostics, stage) {
  const settings = config();
  setSourceSettings(settings);
  function remember(text) {
    for (const line of text.trimEnd().split('\n').slice(-40)) {
      if (stage.tail.length === 40) stage.tail.shift();
      stage.tail.push(line.slice(0, 4096));
    }
  }
  function output(line, stream) {
    const normalize = (file, packageId, diagnosticManifest) => {
      const pkg = sourcePackages.get(packageId);
      const owner = pkg?.manifest_path ?? diagnosticManifest;
      const base = stage.source === 'cc' || stage.source === 'link' ? stage.cwd : sourceWorkspace;
      const ownerRoot = sourceRoots.find((entry) => entry.packageId === packageId);
      const bases = ownerRoot ? [ownerRoot.directory, base] : owner ? [dirname(owner), base] : [base];
      return resolveSource(file, { bases, rootId: ownerRoot?.id, external: !!pkg?.source });
    };
    if (stage.name === 'Cargo' && stream === 'stdout') {
      const parsed = cargoLine(line, { normalize });
      diagnostics.add(parsed.diagnostic);
      if (parsed.log !== undefined) {
        remember(parsed.log);
        log(parsed.diagnostic?.severity ?? 'log', parsed.log.replace(/\n?$/, '\n'));
      }
    } else {
      remember(line);
      diagnostics.add(compilerLine(line, stage.source, normalize, sourceManifest));
      log('log', line + '\n');
    }
  }
  function phase(name, source = 'rust', cwd = root) { Object.assign(stage, { name, source, cwd, tail: [] }); }
  agent.configure(settingsDefaults(settings));
  const manifest = resolve(project, settings.manifest);
  watch([manifest, resolve(manifest, '../src'), resolve(manifest, '../Canopus.toml'),
    ...(settings.watch ?? []).map((path) => resolve(project, path))]);
  phase('构建工具');
  const { lvgl, emcc, emar, env, cargo, compiler, emscripten } = resolveTools();
  const cargoEnvironment = {
    ...env,
    CARGO_TARGET_DIR: cargoTarget,
    CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS: '-C panic=abort',
  };
  const features = settings.features?.length ? ['--features', settings.features.join(',')] : [];
  phase('Cargo metadata');
  const metadata = JSON.parse(await run(cargo,
    ['metadata', ...features, '--format-version', '1', '--filter-platform', target, '--manifest-path', manifest],
    { cwd: root, env: cargoEnvironment }, true, output));
  const canonicalManifest = realpathSync(manifest);
  const packageInfo = metadata.packages.find(({ manifest_path }) => manifest_path === manifest || manifest_path === canonicalManifest);
  const dependencies = packageInfo ? dependencyInfo(metadata, packageInfo) : [];
  if (packageInfo) {
    sourceWorkspace = realpathSync(metadata.workspace_root);
    sourcePackages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
    sourceRoots = sourceCatalog(metadata, packageInfo, realpathSync);
    diagnosticVersions = diagnosticDependencyVersions(metadata, packageInfo, dependencies);
  }
  const library = packageInfo?.targets.find(({ crate_types }) => crate_types.includes('staticlib'));
  if (!library) throw new Error('预览 Cargo.toml 需要声明 [lib] crate-type = ["staticlib"]。');
  const info = projectInfo(settings);
  const lvglHeader = join(lvgl, 'lv_version.h');
  const versionHeader = existsSync(lvglHeader) ? readFileSync(lvglHeader, 'utf8') : '';
  const lvglVersion = ['MAJOR', 'MINOR', 'PATCH'].map((part) => versionHeader.match(new RegExp(`#define\\s+LVGL_VERSION_${part}\\s+(\\d+)`))?.[1]);
  for (const dependency of metadata.packages.filter(({ source }) => source === null)) {
    const folder = resolve(dependency.manifest_path, '..');
    watch([dependency.manifest_path, join(folder, 'src'), ...dependency.targets.map(({ src_path }) => src_path)]);
  }

  const nativeBuild = join(native, compiler);
  mkdirSync(nativeBuild, { recursive: true });
  const link = join(nativeBuild, 'lvgl');
  if (!existsSync(link)) symlinkSync(lvgl, link, 'dir');
  for (const name of ['Makefile', 'browser.c']) {
    const from = join(root, 'native', name);
    const to = join(nativeBuild, name);
    if (!existsSync(to) || !readFileSync(from).equals(readFileSync(to))) cpSync(from, to);
  }
  phase('Cargo');
  await run(cargo, ['build', '--message-format=json', ...features, '--lib', '--release', '--target', target, '--manifest-path', manifest],
    { cwd: root, env: cargoEnvironment }, false, output);
  phase('Make', 'cc', nativeBuild);
  await run('make', ['-s', '-j', process.env.AERIS_BUILD_JOBS ?? '8', 'EMCC=' + emcc, 'EMAR=' + emar],
    { cwd: nativeBuild, env }, false, output);

  const stagingDirectory = mkdtempSync(join(buildRoot, 'preview-'));
  const staging = join(stagingDirectory, 'preview.html');
  try {
    const shell = join(stagingDirectory, 'shell.html');
    const reload = readFileSync(join(root, 'native/reload.js'), 'utf8');
    writeFileSync(shell, readFileSync(join(root, 'native/shell.html'), 'utf8')
      .replace('<!-- AERIS_RELOAD_SCRIPT -->', () => '<script>\n' + reload + '\n</script>'));
    phase('Emscripten 链接', 'link', nativeBuild);
    await run(emcc, ['-Os', '-flto', '-sSINGLE_FILE=1', '-sEXPORTED_RUNTIME_METHODS=UTF8ToString,callMain', '-sALLOW_MEMORY_GROWTH=1', '-sSTACK_SIZE=131072',
      '--shell-file', shell, 'browser.o',
      join(cargoEnvironment.CARGO_TARGET_DIR, target, 'release', 'lib' + library.name.replaceAll('-', '_') + '.a'),
      'liblvgl.a', '-o', staging],
    { cwd: nativeBuild, env }, false, output);
    const license = [join(aerisRoot, 'LICENSE'), join(lvgl, 'LICENCE.txt'),
      join(aerisRoot, 'crates/aeris-ui/fonts/OFL.txt')].map((path) => readFileSync(path, 'utf8')).join('\n');
    const html = readFileSync(staging, 'utf8');
    writeFileSync(staging, html.replace('<head>', '<head><meta name="aeris-storage" content="' + storageId + '">'));
    appendFileSync(staging, '\n<!--\n' + license + '\n-->\n');
    renameSync(staging, preview);
  } finally {
    rmSync(stagingDirectory, { recursive: true, force: true });
  }
  return {
    ...info,
    app: { ...info.app, package: packageInfo.name, version: info.app.version ?? packageInfo.version },
    tools: { ...info.tools, dependencies, emscripten,
      lvgl: lvglVersion.every(Boolean) ? lvglVersion.join('.') : undefined },
  };
}

async function runQueued() {
  if (stopped || active || queuedBuildId === null) return;
  active = true;
  buildId = queuedBuildId;
  const clean = queuedClean;
  const refresh = queuedRefresh;
  queuedBuildId = null;
  queuedClean = false;
  queuedRefresh = false;
  updateStatus('building');
  const diagnostics = buildDiagnostics(buildId);
  const stage = { name: '项目配置', source: 'rust', tail: [] };
  try {
    if (clean) {
      rmSync(cargoTarget, { recursive: true, force: true });
      rmSync(native, { recursive: true, force: true });
      log('info', '已清理 DevBox 构建缓存，开始重新构建。\n');
    }
    publishedProject = await build(diagnostics, stage);
    if (!stopped) {
      publishedBuildId = buildId;
      publishedRefresh = refresh;
      lastDiagnostics = diagnostics.finish(true);
      updateStatus('ready', refresh);
    }
  } catch (error) {
    if (!stopped) {
      log('error', error.message + '\n');
      if (!diagnostics.hasError()) diagnostics.add({ severity: 'error', source: stage.source,
        message: stage.name + '：' + error.message, codeFrame: [], notes: [], rendered: stage.tail.join('\n') || undefined });
      lastDiagnostics = diagnostics.finish(false);
      updateStatus('failed', refresh);
    }
  } finally {
    active = false;
    if (queuedBuildId !== null && !stopped && !debounce) void runQueued();
  }
}

function queue({ clean = false, refresh = false } = {}) {
  queuedBuildId ??= buildId + 1;
  queuedClean ||= clean;
  if (refresh === 'all' || !queuedRefresh) queuedRefresh = refresh;
  clearTimeout(debounce);
  debounce = setTimeout(() => {
    debounce = undefined;
    void runQueued();
  }, 180);
}

async function serve(req, res, next) {
  const url = new URL(req.url, 'http://localhost');
  if (url.pathname.startsWith('/devbox-')) res.setHeader('Cache-Control', 'no-store');
  try {
    if (['/devbox-agent', '/devbox-agent-preview', '/devbox-agent-settings', '/mcp'].includes(url.pathname)) {
      const port = (httpServer ?? server.httpServer).address()?.port;
      if (!agentReady || !['127.0.0.1:' + port, 'localhost:' + port].includes(req.headers.host)) {
        res.writeHead(403).end();
        return;
      }
      await agent.serve(url.pathname, req, res);
    } else if (url.pathname === '/devbox-theme-palette' || url.pathname === '/devbox-theme-render') {
      if (req.method !== 'POST') {
        res.writeHead(405, { Allow: 'POST' }).end();
        return;
      }
      const port = (httpServer ?? server.httpServer).address()?.port;
      const host = req.headers.host;
      if (!['127.0.0.1:' + port, 'localhost:' + port].includes(host) || req.headers.origin !== 'http://' + host) {
        res.writeHead(403).end();
        return;
      }
      const render = url.pathname === '/devbox-theme-render';
      try {
        const { status, data, error } = await compileTheme.serve(req, render);
        res.writeHead(status, { 'Content-Type': render && data ? 'application/octet-stream' : 'application/json; charset=utf-8' })
          .end(data ?? JSON.stringify({ error }));
      } catch (error) {
        res.writeHead(500, { 'Content-Type': 'application/json; charset=utf-8' }).end(JSON.stringify({ error: error.message }));
      }
    } else if (url.pathname === '/devbox-theme' || url.pathname === '/devbox-build') {
      if (req.method !== 'POST') {
        res.writeHead(405, { Allow: 'POST' }).end();
        return;
      }
      const port = (httpServer ?? server.httpServer).address()?.port;
      const host = req.headers.host;
      if (agentMode || !['127.0.0.1:' + port, 'localhost:' + port].includes(host)
          || req.headers.origin !== 'http://' + host) {
        res.writeHead(403).end();
        return;
      }
      if (url.pathname === '/devbox-theme') {
        if (req.headers['content-type']?.split(';')[0] !== 'application/json') {
          res.writeHead(415).end();
          return;
        }
        const { status, changed, theme, error } = await saveThemeConfig(configPath, req);
        if (changed) queue({ refresh: true });
        res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8' })
          .end(JSON.stringify({ changed, theme, error }));
        return;
      }
      const mode = url.searchParams.get('mode');
      if (mode !== 'rebuild' && mode !== 'rebuild-all' && mode !== 'clean') {
        res.writeHead(400).end();
        return;
      }
      queue({ clean: mode === 'clean', refresh: mode === 'rebuild-all' ? 'all' : true });
      res.writeHead(202).end();
    } else if (url.pathname === '/devbox-favicon.png') {
      const icon = await renderFavicon(config());
      res.writeHead(200, { 'Content-Type': 'image/png' }).end(icon);
    } else if (url.pathname === '/devbox-ping') {
      if (req.method === 'GET') res.writeHead(204).end();
      else res.writeHead(405, { Allow: 'GET' }).end();
    } else if (url.pathname === '/devbox-project.json') {
      res.setHeader('Content-Type', 'application/json; charset=utf-8');
      const { title, scenes, devices } = publishedProject;
      res.end(JSON.stringify({ title, scenes, devices, app: publishedProject.app, tools: publishedProject.tools,
        status: buildStatus, ...agent.previewSettings(), publishedBuildId, ...diagnosticsState(), workbenchHmr: !agentMode, logs: history, hasPreview: existsSync(preview), demo }));
    } else if (['/devbox-source', '/devbox-source-location', '/devbox-resources'].includes(url.pathname)) {
      if (!/^(localhost|127\.0\.0\.1)(:\d+)?$/i.test(req.headers.host ?? '')) {
        res.statusCode = 403;
        res.end();
        return;
      }
      if (url.pathname === '/devbox-source') serveSource(url, res);
      else if (req.method === 'GET' && url.pathname === '/devbox-source-location') {
        if (req.headers['sec-fetch-site'] && req.headers['sec-fetch-site'] !== 'same-origin') return res.writeHead(403).end();
        const file = url.searchParams.get('file'), line = Number(url.searchParams.get('line'));
        const found = file && file.length <= 4096 && Number.isSafeInteger(line) && line > 0
          ? resolveSource(file, { bases: [sourceWorkspace, ...sourceRoots.map(({ directory }) => directory)], unique: true }) : undefined;
        if (!found || found.root === 'external') return res.writeHead(404).end();
        const { root, file: path, text } = found;
        res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' })
          .end(JSON.stringify({ root, file: path, codeFrame: frameAround(text, line) }));
      } else if (req.method === 'GET') serveResources(url, res);
      else res.writeHead(405, { Allow: 'GET' }).end();
    } else if (url.pathname === '/preview.html') {
      if (agent && url.searchParams.has('agentBuild') && (url.searchParams.get('agentBuild') !== String(publishedBuildId)
          || agentBuildState().state !== 'ready')) {
        res.writeHead(409).end();
        return;
      }
      const requestedBuild = url.searchParams.get('workbenchBuild');
      if (requestedBuild !== null && requestedBuild !== String(publishedBuildId ?? '')) {
        res.writeHead(409).end();
        return;
      }
      if (!existsSync(preview)) {
        res.statusCode = 503;
        res.end();
        return;
      }
      const device = url.searchParams.get('device');
      const { devices, isolatedStorage, scenes, theme } = publishedProject;
      if (device !== null && !devices.some(({ id }) => id === device)) {
        res.writeHead(404).end();
        return;
      }
      const scene = url.searchParams.get('scene') ?? '';
      if (requestedBuild !== null && (scenes.length ? !scenes.some(({ id }) => id === scene) : scene !== '')) {
        res.writeHead(404).end();
        return;
      }
      res.setHeader('Content-Type', 'text/html; charset=utf-8');
      res.setHeader('Cache-Control', 'no-store');
      res.end(embedDisplays(readFileSync(preview, 'utf8'), devices, isolatedStorage, theme));
    } else next();
  } catch {
    res.statusCode = 500;
    res.end();
  }
}

async function shutdown() {
  if (stopped) return;
  stopped = true;
  clearTimeout(debounce);
  const current = child;
  const closed = Promise.allSettled([agent?.close(), server?.close(), httpServer && new Promise((done) => {
    httpServer.close(done);
    httpServer.closeAllConnections();
  })]);
  if (current?.pid !== undefined) {
    const exited = new Promise((done) => current.once('close', done));
    function kill(signal) {
      try {
        if (process.platform === 'win32') current.kill(signal);
        else process.kill(-current.pid, signal);
      } catch { /* 构建进程已退出。 */ }
    }
    kill('SIGTERM');
    const force = setTimeout(() => kill('SIGKILL'), 3000);
    await exited;
    clearTimeout(force);
  }
  await closed;
  rmSync(agentDirectory, { recursive: true, force: true });
}

try {
  const initial = config();
  publishedProject = projectInfo(initial);
  setSourceSettings(initial);
  const { createAgent } = await import('./agent.mjs');
  agent = createAgent({ buildState: agentBuildState, directory: agentDirectory,
    onSettingsChanged: () => server?.ws.send('aeris:settings', {}) });
  if (agentMode) httpServer = createHttpServer();
  const port = agentMode ? 0 : Number(process.env.AERIS_DEVBOX_PORT ?? 5173);
  if (!Number.isInteger(port) || port < 0 || port > 65535) throw new Error('AERIS_DEVBOX_PORT 需要有效的端口号。');
  // The watched demo must not import Vite's transient config bundle.
  server = await createServer({ root, cacheDir: join(buildRoot, 'vite'), ...(demo && { configLoader: 'runner' }),
    server: { host: '127.0.0.1', port, ...(agentMode && { middlewareMode: true, hmr: false, ws: false }) }, plugins: [{
    name: 'aeris-devbox',
    configureServer(vite) {
      vite.middlewares.use(serve);
      vite.watcher.add([...watcherPaths]);
      vite.watcher.on('all', (event, path) => {
        if (!['add', 'change', 'unlink'].includes(event)) return;
        if (path.startsWith(join(aerisRoot, 'crates') + sep)) compileTheme.invalidate();
        if ([...watcherPaths].some((entry) => path === entry || path.startsWith(entry + sep))) queue();
      });
    },
  }] });
  process.once('SIGINT', shutdown);
  process.prependOnceListener('SIGTERM', shutdown);
  if (process.platform !== 'win32') process.once('SIGHUP', shutdown);
  if (agentMode) {
    httpServer.on('request', server.middlewares);
    httpServer.listen(0, '127.0.0.1');
    await once(httpServer, 'listening');
  } else {
    await server.listen();
    server.printUrls();
  }
  agent.start((httpServer ?? server.httpServer).address().port, settingsDefaults(initial), agentMode);
  agentReady = true;
  queue();
} catch (error) {
  console.error(error.message);
  await shutdown();
  process.exitCode = 1;
}
