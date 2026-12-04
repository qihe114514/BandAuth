import { createHash } from 'node:crypto';
import { dirname, isAbsolute, relative, resolve, sep } from 'node:path';

const limits = { error: 20, warning: 50 };
const strip = (text) => text.replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, '');
const slash = (path) => path.split(sep).join('/');
const positive = (value) => Number.isSafeInteger(value) && value > 0 ? value : undefined;

export function reachablePackages(metadata, rootPackage) {
  const graph = new Map(metadata.resolve?.nodes.map(({ id, dependencies }) => [id, dependencies]));
  const seen = new Set();
  const pending = [rootPackage.id];
  while (pending.length) {
    const id = pending.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    pending.push(...(graph.get(id) ?? []));
  }
  return metadata.packages.filter(({ id }) => seen.has(id));
}

export function lockedDependencies(packages, rootPackage) {
  const byName = new Map();
  for (const entry of packages) {
    if (!byName.has(entry.name)) byName.set(entry.name, []);
    byName.get(entry.name).push(entry);
  }
  const root = byName.get(rootPackage.name)?.find(({ version, source }) =>
    version === rootPackage.version && (source ?? null) === rootPackage.source);
  const pending = root ? [root] : [];
  const visited = new Set();
  while (pending.length) {
    const dependency = pending.pop();
    if (visited.has(dependency)) continue;
    visited.add(dependency);
    for (const reference of dependency.dependencies ?? []) {
      const [, name, version, source] = reference.match(/^(\S+)(?: (\S+))?(?: \((.+)\))?$/) ?? [];
      const matches = byName.get(name)?.filter((item) => (!version || item.version === version)
        && (!source || item.source === source));
      if (matches?.length === 1) pending.push(matches[0]);
    }
  }
  return [...visited];
}

export function sourceCatalog(metadata, rootPackage, canonicalize) {
  return [rootPackage, ...reachablePackages(metadata, rootPackage)
    .filter(({ id, source }) => id !== rootPackage.id && source === null)
    .sort((a, b) => a.name.localeCompare(b.name) || a.manifest_path.localeCompare(b.manifest_path))]
    .map(({ id, name, manifest_path }, index) => {
      const alias = dirname(manifest_path);
      const directory = canonicalize(alias);
      const hash = createHash('sha256').update(directory).digest('hex').slice(0, 12);
      return { id: index === 0 ? 'app' : `dep:${name}:${hash}`, app: index === 0, label: name, directory, alias, packageId: id };
    });
}

export function normalizeLocation(file, { roots, bases, readSource, rootId, unique = false, external = false }) {
  if (!file || typeof file !== 'string') return;
  const display = { root: 'external', file: slash(file) };
  if (external || /^<.*>$/.test(file) || file.includes('\0')) return display;
  const absolutePaths = new Set(isAbsolute(file) ? [resolve(file)] : bases.map((base) => resolve(base, file)));
  // Cargo may report a manifest directory through a system alias such as /var on macOS.
  for (const absolute of [...absolutePaths]) {
    for (const { directory, alias } of roots) {
      if (!alias || alias === directory || !absolute.startsWith(alias + sep)) continue;
      absolutePaths.add(resolve(directory, relative(alias, absolute)));
    }
  }
  const ordered = [...roots].sort((a, b) => Number(b.id === rootId) - Number(a.id === rootId)
    || b.directory.length - a.directory.length);
  const matches = [];
  for (const absolute of absolutePaths) {
    for (const root of ordered) {
      const path = relative(root.directory, absolute);
      if (!path || path === '..' || path.startsWith('..' + sep) || isAbsolute(path)) continue;
      const local = slash(path);
      const text = readSource(root.directory, local);
      if (text === undefined) continue;
      const match = { root: root.id, file: local, text };
      if (!unique) return match;
      matches.push(match);
      break;
    }
  }
  return matches.length === 1 ? matches[0] : display;
}

export function frameAround(text, line, column, endLine = line) {
  if (text === undefined || !positive(line)) return [];
  const lines = text.split(/\r?\n/);
  if (lines.length > 1 && lines.at(-1) === '') lines.pop();
  if (line > lines.length) return [];
  const last = Math.min(lines.length, Math.max(line, endLine));
  const length = last - line + 9;
  const start = Math.max(1, Math.min(line - 4, lines.length - length + 1));
  return lines.slice(start - 1, start - 1 + length).map((text, index) => ({
    line: start + index, text,
    ...(start + index === line && positive(column) ? { highlight: [column, column + 1] } : {}),
  }));
}

function position(normalized, line, column, endLine, endColumn) {
  if (!normalized) return;
  return { root: normalized.root, file: normalized.file, line: positive(line), column: positive(column),
    endLine: positive(endLine), endColumn: positive(endColumn) };
}

// Returns a human-readable log separately from the structured diagnostic.
export function cargoLine(line, context) {
  let record;
  try { record = line.startsWith('{') ? JSON.parse(line) : undefined; } catch { /* plain output */ }
  if (!record || typeof record.reason !== 'string') return { log: line };
  if (record.reason !== 'compiler-message' || !record.message) return {};
  const { message, level, code, rendered, spans = [], children = [] } = record.message;
  const log = rendered || `${level}: ${message}`;
  if (!(level in limits) || typeof message !== 'string') return { log };
  const primary = spans.find((span) => span.is_primary && span.file_name) ?? spans.find((span) => span.file_name);
  const chain = [];
  for (let span = primary; span; span = span.expansion?.span) if (span.file_name) chain.push(span);
  const normalized = chain.map((span) => context.normalize(span.file_name, record.package_id, record.manifest_path));
  const sourceLocations = new Map(chain.map(({ file_name }, index) => [file_name, normalized[index]]));
  function spanLocation({ file_name, line_start, column_start, line_end, column_end }) {
    if (!sourceLocations.has(file_name)) {
      sourceLocations.set(file_name, context.normalize(file_name, record.package_id, record.manifest_path));
    }
    return position(sourceLocations.get(file_name), line_start, column_start, line_end, column_end);
  }
  function suggestedEdits(spans) {
    return spans.filter(({ suggested_replacement }) => typeof suggested_replacement === 'string')
      .map((span) => ({ location: spanLocation(span), replacement: span.suggested_replacement,
        ...(span.suggestion_applicability === 'HasPlaceholders' ? { hasPlaceholders: true } : {}) }));
  }
  const notes = children.map(({ level, message, spans = [] }) => {
    const edits = suggestedEdits(spans);
    return { level, message, ...(edits.length ? { edits } : {}) };
  });
  const directEdits = suggestedEdits(spans);
  if (directEdits.length) notes.push({ level: 'help', message: '编译器建议修改以下范围。', edits: directEdits });
  const local = normalized.findIndex((item) => item?.root !== 'external' && item);
  const index = local < 0 ? 0 : local;
  const span = chain[index];
  const resolved = normalized[index];
  const location = span && position(resolved, span.line_start, span.column_start, span.line_end, span.column_end);
  const seenReferences = new Set(location ? [`${location.root}/${location.file}`] : []);
  const relatedLocations = [];
  function addRelated(spans, definition = false) {
    for (const span of spans) {
      const relatedLocation = spanLocation(span);
      if (!relatedLocation || relatedLocation.root === 'external') continue;
      const row = definition && span.text?.length === 1 && span.text[0];
      const highlighted = row ? Array.from(row.text).slice(row.highlight_start - 1, row.highlight_end - 1).join('') : '';
      const symbol = /^[A-Za-z_]\w*$/.test(highlighted) ? highlighted : undefined;
      const key = `${relatedLocation.root}/${relatedLocation.file}${symbol ? '#' + symbol : ''}`;
      if (seenReferences.has(key)) continue;
      seenReferences.add(key);
      relatedLocations.push(symbol ? { ...relatedLocation, symbol } : relatedLocation);
    }
  }
  addRelated(spans);
  for (const child of children) addRelated(child.spans ?? [], /\bdefined here$/.test(child.message));
  const snippet = (span?.text ?? []).map(({ text, highlight_start, highlight_end }, offset) => ({
    line: span.line_start + offset, text,
    ...(positive(highlight_start) && positive(highlight_end) ? { highlight: [highlight_start, highlight_end] } : {}),
  }));
  const contextRows = frameAround(resolved?.text, location?.line, location?.column, snippet.at(-1)?.line);
  const byLine = new Map([...contextRows, ...snippet].map((row) => [row.line, row]));
  const codeFrame = [...byLine.values()].sort((a, b) => a.line - b.line);
  return { log, diagnostic: { severity: level, source: 'rust', message, code: code?.code,
    location, ...(relatedLocations.length ? { relatedLocations } : {}), codeFrame, notes, rendered: rendered && strip(rendered) } };
}

export function compilerLine(raw, stage, normalize, manifest) {
  const line = strip(raw);
  const match = line.match(/^(.+?):(\d+)(?::(\d+))?:\s*(fatal error|error|warning):\s*(.+)$/);
  if (match && (stage === 'cc' || stage === 'link' || stage === 'rust')) {
    const [, file, row, column, level, message] = match;
    const normalized = normalize(file);
    const location = position(normalized, Number(row), Number(column));
    return { severity: level === 'warning' ? 'warning' : 'error', source: stage, message, location,
      codeFrame: frameAround(normalized?.text, location?.line, location?.column), notes: [] };
  }
  const warning = line.match(/^(?:.*?:\s*)?warning:\s*(.+)$/);
  if (warning && !/^\d+ warnings? emitted$|^\x60.*\x60 .*generated \d+ warnings?/.test(warning[1])) {
    const file = warning[1].startsWith('unused manifest key:') ? manifest : undefined;
    return { severity: 'warning', source: stage, message: warning[1],
      location: file && position(normalize(file)), codeFrame: [], notes: [] };
  }
}

export function buildDiagnostics(buildId) {
  const errors = [], warnings = [];
  const seen = new Set();
  return {
    add(diagnostic) {
      if (!diagnostic) return;
      const { location, severity, message } = diagnostic;
      const list = severity === 'error' ? errors : warnings;
      if (list.length >= limits[severity]) return;
      const key = JSON.stringify([severity, location?.root, location?.file, location?.line, location?.column, message]);
      if (seen.has(key)) return;
      seen.add(key);
      list.push({ ...diagnostic, kind: 'build', id: `${buildId}:${severity}:${list.length}` });
    },
    finish(success) { return { buildId, errors: success ? [] : errors, warnings }; },
    hasError() { return errors.length > 0; },
  };
}
