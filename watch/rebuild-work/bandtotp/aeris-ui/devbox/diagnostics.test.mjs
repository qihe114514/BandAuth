import assert from 'node:assert/strict';
import { test } from 'node:test';
import { resolve } from 'node:path';
import { buildDiagnostics, cargoLine, compilerLine, frameAround, lockedDependencies, normalizeLocation, sourceCatalog } from './diagnostics.mjs';

const app = resolve('/workspace/app'), dep = resolve('/other/pkg');
const roots = [{ id: 'app', directory: app }, { id: 'dep', directory: dep }];
const files = new Map([[app + '/src/lib.rs', 'one\ntwo\nthree\nfour\nfive'],
  [dep + '/src/lib.rs', 'dependency'], [app + '/Cargo.toml', '[package]']]);
const normalize = (file, options = {}) => normalizeLocation(file, {
  roots, bases: [app, dep], readSource: (base, path) => files.get(base + '/' + path), ...options,
});
const span = (file_name, options = {}) => ({ file_name, line_start: 3, column_start: 2,
  line_end: 3, column_end: 4, text: [], ...options });
const cargo = (message) => cargoLine(JSON.stringify({ reason: 'compiler-message', message }), { normalize });

test('locked dependencies associate a native-only SDK with the selected app', () => {
  const sdkSource = 'git+https://example.test/Canopus#abc123';
  const rootPackage = { name: 'app', version: '1.0.0', source: null };
  const locked = [
    { name: 'app', version: '1.0.0', dependencies: ['aeris-ui'] },
    { name: 'aeris-ui', version: '0.1.0', dependencies: [`canopus-runtime 0.2.1 (${sdkSource})`] },
    { name: 'canopus-runtime', version: '0.2.1', source: sdkSource },
    { name: 'canopus-runtime', version: '0.2.1', source: 'git+https://example.test/Other#def456' },
    { name: 'canopus-runtime', version: '0.3.0' },
  ];
  assert.deepEqual(lockedDependencies(locked, rootPackage), locked.slice(0, 3));
});

test('Cargo captures primary span, snippet, notes and rendered log', () => {
  const rendered = '\u001b[31merror[E0308]\u001b[0m';
  const result = cargo({ message: 'mismatch', level: 'error', code: { code: 'E0308' },
    spans: [span('secondary.rs'), span('src/lib.rs', { is_primary: true, text: [{ text: 'three', highlight_start: 2, highlight_end: 4 }] })],
    children: [{ level: 'help', message: 'try this' }], rendered });
  assert.equal(result.log, rendered);
  assert.equal(result.diagnostic.rendered, 'error[E0308]');
  assert.equal(result.diagnostic.code, 'E0308');
  assert.equal(result.diagnostic.location.root, 'app');
  assert.deepEqual(result.diagnostic.codeFrame.map(({ line }) => line), [1, 2, 3, 4, 5]);
  assert.deepEqual(result.diagnostic.codeFrame[2], { line: 3, text: 'three', highlight: [2, 4] });
  assert.deepEqual(result.diagnostic.notes, [{ level: 'help', message: 'try this' }]);
});

test('Cargo diagnostics retain grouped compiler edits, including deletions', () => {
  const issue = cargo({ level: 'warning', message: 'unused variable', spans: [span('src/lib.rs')], children: [
    { level: 'note', message: 'lint level' },
    { level: 'help', message: 'rename the binding and remove the old use', spans: [
      span('src/lib.rs', { suggested_replacement: '_value' }),
      span(dep + '/src/lib.rs', { line_start: 1, line_end: 1, suggested_replacement: '' }),
      span('src/lib.rs', { suggested_replacement: null }),
    ] },
  ] }).diagnostic;
  assert.deepEqual(issue.notes, [
    { level: 'note', message: 'lint level' },
    { level: 'help', message: 'rename the binding and remove the old use', edits: [
      { location: { root: 'app', file: 'src/lib.rs', line: 3, column: 2, endLine: 3, endColumn: 4 }, replacement: '_value' },
      { location: { root: 'dep', file: 'src/lib.rs', line: 1, column: 2, endLine: 1, endColumn: 4 }, replacement: '' },
    ] },
  ]);
  assert.deepEqual(issue.relatedLocations, [
    { root: 'dep', file: 'src/lib.rs', line: 1, column: 2, endLine: 1, endColumn: 4 },
  ]);
});

test('Cargo diagnostics retain the dependency symbol and mark placeholder edits', () => {
  const issue = cargo({ level: 'error', message: 'missing argument', spans: [span('src/lib.rs')], children: [
    { level: 'note', message: 'function defined here', spans: [span(dep + '/src/lib.rs', {
      text: [{ text: 'pub fn button(options: Options)', highlight_start: 8, highlight_end: 14 }],
    })] },
    { level: 'help', message: 'provide the argument', spans: [span('src/lib.rs', {
      suggested_replacement: '(/* Options */)', suggestion_applicability: 'HasPlaceholders',
    })] },
  ] }).diagnostic;
  assert.equal(issue.relatedLocations[0].root, 'dep');
  assert.equal(issue.relatedLocations[0].symbol, 'button');
  assert.equal(issue.notes[1].edits[0].hasPlaceholders, true);
});

test('code frames show four lines on either side and borrow context at file boundaries', () => {
  const source = Array.from({ length: 14 }, (_, index) => 'line ' + (index + 1)).join('\r\n') + '\r\n';
  assert.deepEqual(frameAround(source, 7, 3).map(({ line }) => line), [3, 4, 5, 6, 7, 8, 9, 10, 11]);
  assert.deepEqual(frameAround(source, 2).map(({ line }) => line), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
  assert.deepEqual(frameAround(source, 14).map(({ line }) => line), [6, 7, 8, 9, 10, 11, 12, 13, 14]);
  assert.deepEqual(frameAround(source, 15), []);

  const data = JSON.stringify({ reason: 'compiler-message', message: { message: 'multi-line warning', level: 'warning',
    spans: [span('src/lib.rs', { line_start: 7, line_end: 8, text: [
      { text: 'compiler line 7', highlight_start: 3, highlight_end: 8 },
      { text: 'compiler line 8', highlight_start: 1, highlight_end: 4 },
    ] })] } });
  const enriched = cargoLine(data, { normalize: () => ({ root: 'app', file: 'src/lib.rs', text: source }) }).diagnostic.codeFrame;
  assert.deepEqual(enriched.map(({ line }) => line), [3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
  assert.deepEqual(enriched[4], { line: 7, text: 'compiler line 7', highlight: [3, 8] });
  assert.deepEqual(enriched[5], { line: 8, text: 'compiler line 8', highlight: [1, 4] });
  assert.equal(cargoLine(data, { normalize: () => ({ root: 'external', file: 'src/lib.rs' }) }).diagnostic.codeFrame.length, 2);
});

test('Cargo handles expansion, missing spans and protocol frames', () => {
  const expanded = cargo({ level: 'warning', message: 'expanded', spans: [
    span('<macro>', { is_primary: true, expansion: { span: span('src/lib.rs') } }),
  ] }).diagnostic;
  assert.equal(expanded.location.root, 'app');
  assert.equal(expanded.codeFrame.length, 5);
  assert.equal(cargo({ level: 'error', message: 'missing spans' }).diagnostic.location, undefined);
  assert.deepEqual(cargoLine('{"reason":"compiler-artifact"}', {}), {});
  assert.deepEqual(cargoLine('plain output', {}), { log: 'plain output' });
});

test('native and manifest diagnostics preserve location and severity', () => {
  const issue = compilerLine('src/lib.rs:3:2: fatal error: missing header', 'cc', normalize);
  assert.equal(issue.severity, 'error');
  assert.equal(issue.location.line, 3);
  assert.equal(issue.location.column, 2);
  assert.equal(compilerLine('warning: unused manifest key: extra', 'rust', normalize, app + '/Cargo.toml').location.file, 'Cargo.toml');
  assert.equal(compilerLine('warning: 2 warnings emitted', 'rust', normalize), undefined);
});

test('source catalog includes only reachable local dependencies with distinct IDs', () => {
  const pkg = (id, name, manifest_path, source = null) => ({ id, name, manifest_path, source });
  const root = pkg('app', 'application', app + '/Cargo.toml');
  const packages = [root, pkg('a', 'same', dep + '/Cargo.toml'), pkg('b', 'same', '/extra/Cargo.toml'),
    pkg('c', 'unrelated', '/unrelated/Cargo.toml'), pkg('d', 'git', '/git/Cargo.toml', 'git+sample')];
  const catalog = sourceCatalog({ packages, resolve: { nodes: [{ id: 'app', dependencies: ['a', 'b', 'd'] }] } }, root, (path) => path);
  assert.deepEqual(catalog.map(({ label }) => label), ['application', 'same', 'same']);
  assert.equal(new Set(catalog.map(({ id }) => id)).size, 3);
  assert.equal(normalize('src/lib.rs', { unique: true }).root, 'external');
  assert.equal(normalize(dep + '/src/lib.rs', { unique: true }).root, 'dep');
  assert.equal(normalize('../outside.rs').root, 'external');
  assert.equal(normalize('src/lib.rs', { external: true }).root, 'external');
});

test('build snapshots deduplicate and cap each severity independently', () => {
  const result = buildDiagnostics(3);
  for (const severity of ['error', 'warning']) {
    for (let i = 0; i < 60; i++) {
      const entry = { severity, message: 'problem ' + i, codeFrame: [], notes: [] };
      result.add(entry);
      result.add(entry);
    }
  }
  const failure = result.finish(false);
  assert.equal(failure.errors.length, 20);
  assert.equal(failure.warnings.length, 50);
  assert.equal(failure.errors[19].id, '3:error:19');
  assert.equal(result.finish(true).errors.length, 0);
  assert.equal(result.finish(true).warnings.length, 50);
});
