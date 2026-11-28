import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, realpathSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, extname, join } from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { parse, stringify } from 'smol-toml';
import { parseTOML } from 'toml-eslint-parser';

const colors = ['background', 'primary_text', 'secondary_text', 'accent', 'switch', 'error', 'ring', 'success', 'warning'];
const hex = /^#[0-9a-f]{6}$/i;
const styles = ['glass', 'flat'];
const tones = ['default', 'dark', 'light'];
const revisionOf = (source) => createHash('sha256').update(source).digest('hex');
const isTable = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);

function describeTheme(source, filename) {
  const { theme } = parse(source);
  const { button_style: style, accent_button_tone: accentButtonTone, colors: configured, ...other } = isTable(theme) ? theme : {};
  const palette = isTable(configured) ? configured : {};
  const known = Object.fromEntries(colors.filter((key) => typeof palette[key] === 'string').map((key) => [key, palette[key]]));
  const extraColors = Object.fromEntries(Object.entries(palette).filter(([key]) => !colors.includes(key)));
  if (Object.keys(extraColors).length) other.colors = extraColors;
  return {
    filename, revision: revisionOf(source), style, accentButtonTone, colors: known,
    ...(Object.keys(other).length && { extra: stringify({ theme: other }) }),
  };
}

export function readThemeConfig(path) {
  return extname(path) === '.toml' ? describeTheme(readFileSync(path, 'utf8'), basename(path)) : undefined;
}

function assignment(source, path, value) {
  const [top] = parseTOML(source).body;
  const containers = [{ path: [], node: top }];
  const samePrefix = (keys) => keys.every((key, index) => key === path[index]);
  const keyPath = (key) => key.keys.map((part) => part.name ?? part.value);
  let match;

  function visit(node, base) {
    for (const entry of node.body) {
      if (entry.type === 'TOMLTable') {
        if (entry.kind === 'standard' && samePrefix(entry.resolvedKey)) {
          containers.push({ path: entry.resolvedKey, node: entry });
          visit(entry, entry.resolvedKey);
        }
      } else {
        const keys = [...base, ...keyPath(entry.key)];
        if (!samePrefix(keys)) continue;
        if (keys.length === path.length) {
          match = entry.value;
        } else if (entry.value.type === 'TOMLInlineTable') {
          containers.push({ path: keys, node: entry.value });
          visit(entry.value, keys);
        }
      }
    }
  }

  visit(top, []);
  if (match) {
    if (match.value === value) return source;
    return source.slice(0, match.range[0]) + JSON.stringify(value) + source.slice(match.range[1]);
  }

  const { path: base, node } = containers.sort((a, b) => b.path.length - a.path.length)[0];
  const pair = path.slice(base.length).join('.') + ' = ' + JSON.stringify(value);
  if (node.type === 'TOMLInlineTable') {
    const end = node.body.at(-1)?.range[1];
    const at = end ?? node.range[0] + 1;
    return source.slice(0, at) + (end === undefined ? '' : ', ') + pair + source.slice(at);
  }

  const newline = source.includes('\r\n') ? '\r\n' : '\n';
  const previous = node.body.filter((entry) => entry.type === 'TOMLKeyValue').at(-1)?.range[1]
    ?? node.key?.range[1];
  if (previous !== undefined) {
    const lineEnd = source.indexOf('\n', previous);
    if (lineEnd < 0) return source + newline + pair + newline;
    const at = lineEnd + 1;
    return source.slice(0, at) + pair + newline + source.slice(at);
  }
  const firstTable = top.body.find((entry) => entry.type === 'TOMLTable');
  if (firstTable) return pair + newline + newline + source;
  return source + (source && !source.endsWith('\n') ? newline : '') + pair + newline;
}

export function patchThemeConfig(source, changes) {
  const before = parse(source);
  if ((before.theme !== undefined && !isTable(before.theme))
      || (before.theme?.colors !== undefined && !isTable(before.theme.colors))) {
    throw new Error('主题配置需要使用 [theme] 和 [theme.colors] 表。');
  }
  const theme = before.theme ?? (before.theme = Object.create(Object.getPrototypeOf(before)));
  let next = source;
  if (changes.style !== undefined) {
    theme.button_style = changes.style;
    next = assignment(next, ['theme', 'button_style'], changes.style);
  }
  if (changes.accentButtonTone !== undefined) {
    theme.accent_button_tone = changes.accentButtonTone;
    next = assignment(next, ['theme', 'accent_button_tone'], changes.accentButtonTone);
  }
  for (const [key, color] of Object.entries(changes.colors)) {
    theme.colors ??= Object.create(Object.getPrototypeOf(before));
    theme.colors[key] = color;
    next = assignment(next, ['theme', 'colors', key], color);
  }
  if (next === source) return source;
  if (!isDeepStrictEqual(parse(next), before)) throw new Error('无法安全更新 TOML 中的主题。');
  return next;
}

export function parseThemeInput(value) {
  const requested = value?.colors;
  if ((value?.style !== undefined && !styles.includes(value.style))
      || (value?.accentButtonTone !== undefined && !tones.includes(value.accentButtonTone))
      || !isTable(requested)
      || Object.entries(requested).some(([key, color]) => !colors.includes(key) || typeof color !== 'string' || !hex.test(color))) {
    throw new Error('请使用 #RRGGBB 色值和有效的按钮外观与配色。');
  }
  return {
    button_style: value.style,
    accent_button_tone: value.accentButtonTone,
    colors: Object.fromEntries(Object.entries(requested).map(([key, color]) => [key, color.toUpperCase()])),
  };
}

function readChanges(value) {
  if (typeof value?.revision !== 'string') throw new Error('主题配置缺少版本。');
  const { button_style: style, accent_button_tone: accentButtonTone, colors } = parseThemeInput(value);
  return { style, accentButtonTone, colors };
}

export async function saveThemeConfig(path, request) {
  if (extname(path) !== '.toml') return { status: 415, error: '项目需要 TOML 配置才能保存主题。' };
  let input = '';
  for await (const part of request) {
    input += part.toString('utf8');
    if (input.length > 4096) return { status: 413, error: '主题配置过大。' };
  }
  let value, changes;
  try {
    value = JSON.parse(input);
    changes = readChanges(value);
  } catch (error) {
    return { status: 400, error: error.message };
  }

  const target = realpathSync(path);
  const source = readFileSync(target, 'utf8');
  const filename = basename(path);
  const current = describeTheme(source, filename);
  if (value.revision !== current.revision) return { status: 409, theme: current, error: '项目配置已更新。已读取最新内容，请核对后再次应用。' };
  let next;
  try {
    next = patchThemeConfig(source, changes);
  } catch (error) {
    return { status: 422, error: error.message };
  }
  if (next === source) return { status: 200, theme: current, changed: false };

  const description = describeTheme(next, filename);
  const directory = mkdtempSync(join(dirname(target), '.aeris-theme-'));
  try {
    const staging = join(directory, filename);
    writeFileSync(staging, next, { mode: statSync(target).mode & 0o777 });
    if (readFileSync(target, 'utf8') !== source) {
      return { status: 409, theme: readThemeConfig(path), error: '项目配置已更新。已读取最新内容，请核对后再次应用。' };
    }
    renameSync(staging, target);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
  return { status: 200, theme: description, changed: true };
}
