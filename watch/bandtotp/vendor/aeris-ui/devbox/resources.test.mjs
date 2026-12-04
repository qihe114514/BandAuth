import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { decodeBitmap, encodeBitmap, packBitmap, unpackBitmap } from './web/resources/bitmap.ts';
import { decodeFont, encodeFont, fontCodePoints, fontRepertoire, rasterFont, repertoires } from './web/resources/font.ts';
import { contrastContours, contrastRatio, hueOf } from './web/resources/contrast.ts';
import { patchThemeConfig, readThemeConfig, saveThemeConfig } from './native/theme-config.mjs';

const asset = (name) => readFileSync(new URL('../crates/aeris-ui/assets/' + name, import.meta.url));

test('LVGL v9 encodes non-premultiplied BGRA with the reference header', () => {
  const pixels = { width: 1, height: 1, data: new Uint8ClampedArray([0x11, 0x22, 0x33, 0x44]) };
  const bytes = encodeBitmap(pixels);
  assert.equal(Buffer.from(bytes).toString('hex'), '19100000010001000400000033221144');
  assert.deepEqual(decodeBitmap(bytes), pixels);
  assert.throws(() => decodeBitmap(bytes.subarray(0, -1)), /长度/);
});

test('Aeris LZ4 handles multiple blocks and rejects truncated or trailing data', () => {
  const stock = asset('card-face.bin.lz4');
  const raw = unpackBitmap(stock);
  const { width, height } = decodeBitmap(raw);
  assert.deepEqual([width, height], [328, 98]);
  const packed = packBitmap(raw);
  assert.deepEqual(unpackBitmap(packed), raw);
  assert.throws(() => unpackBitmap(packed.subarray(0, -1)), /分块/);
  assert.throws(() => unpackBitmap(Buffer.concat([stock, new Uint8Array(1)])), /长度/);
});

test('Aeris A8 preserves signed glyph offsets and can identify existing character tables', () => {
  for (const [name, repertoire, count] of [
    ['linoval-regular-24.font', 'latin', 100],
    ['linoval-number-36.font', 'digits', 11],
    ['linoval-clock-22.font', 'clock', 12],
    ['linoval-rounded-44.font', 'title', 9],
  ]) {
    const bytes = asset(name);
    assert.equal(fontRepertoire(name, bytes), repertoire);
    const font = decodeFont(bytes, repertoire);
    assert.equal(font.glyphs.length, count);
    assert.deepEqual(Buffer.from(encodeFont(font)), bytes);
    assert.throws(() => decodeFont(bytes.subarray(0, -1), repertoire), /字符集/);
  }
});

test('source font coverage keeps characters outside the export repertoire and skips unmapped glyphs', () => {
  const font = readFileSync(new URL('../crates/aeris-ui/fonts/LinovalSansAeris-RoundedTitle650.ttf', import.meta.url));
  const coverage = fontCodePoints(Uint8Array.from(font).buffer);
  assert.ok(Array.from(repertoires.title).every((char) => coverage.has(char.codePointAt(0))));
  assert.ok(coverage.has(0x0030));
  assert.ok(!coverage.has(0x0041));
  assert.throws(() => rasterFont('UnusedFont', coverage, 28, 'latin'), /字体缺少字符/);

  // One format 12 group whose first code point maps to .notdef.
  const cmap = Buffer.from('000000010003000a0000000c000c00000000001c0000000000000001000200000002000200000000', 'hex');
  const sfnt = Buffer.from('000100000001000000000000636d6170000000000000001c00000028', 'hex');
  assert.deepEqual([...fontCodePoints(Uint8Array.from(Buffer.concat([sfnt, cmap])).buffer)], [0x20001, 0x20002]);
});

test('theme TOML updates preserve comments, extra keys and the file’s table style', () => {
  const changes = { style: 'flat', colors: { accent: '#123456', ring: '#AA3311' } };
  const sectioned = '# App settings\r\n[theme]\r\nbutton_style = "glass" # restyle\r\n'
    + '\r\n[theme.colors]\r\naccent = "#0091FF" # brand\r\nextra = "#ABCDEF"\r\n\r\n[devbox]\r\ntitle = "Gallery"\r\n';
  assert.equal(patchThemeConfig(sectioned, changes),
    sectioned.replace('"glass"', '"flat"').replace('#0091FF', '#123456')
      .replace('extra = "#ABCDEF"\r\n', 'extra = "#ABCDEF"\r\nring = "#AA3311"\r\n'));
  const inline = 'theme = { button_style = "glass", colors = { accent = "#0091FF" } } # Keep\n';
  assert.equal(patchThemeConfig(inline, changes), 'theme = { button_style = "flat", colors = { accent = "#123456", ring = "#AA3311" } } # Keep\n');
  const dotted = 'theme.colors.accent = "#0091FF"\n[devbox]\nmanifest = "Cargo.toml"\n';
  assert.equal(patchThemeConfig(dotted, changes), 'theme.colors.accent = "#123456"\ntheme.button_style = "flat"\ntheme.colors.ring = "#AA3311"\n[devbox]\nmanifest = "Cargo.toml"\n');
});

test('saving a theme rejects stale edits and only changes the requested settings', async () => {
  const directory = mkdtempSync(join(tmpdir(), 'aeris-theme-config-test-'));
  try {
    const path = join(directory, 'aeris.config.toml');
    const initial = '[devbox]\ntitle = "Gallery"\n';
    writeFileSync(path, initial);
    const { revision } = readThemeConfig(path);
    const request = (body) => [Buffer.from(JSON.stringify({ revision, ...body }))];
    const saved = await saveThemeConfig(path, request({ style: 'glass', accentButtonTone: 'default', colors: { error: '#aabbcc' } }));
    assert.equal(saved.status, 200);
    assert.equal(saved.theme.colors.error, '#AABBCC');
    assert.equal(saved.theme.accentButtonTone, 'default');
    const updated = readFileSync(path, 'utf8');
    assert.match(updated, /\[devbox\]\ntitle = "Gallery"/);
    const stale = await saveThemeConfig(path, request({ style: 'flat', colors: {} }));
    assert.equal(stale.status, 409);
    assert.equal(stale.theme.revision, saved.theme.revision);
    assert.equal(readFileSync(path, 'utf8'), updated);
    const invalid = await saveThemeConfig(path, request({ revision: saved.theme.revision, colors: { error: 'red' } }));
    assert.equal(invalid.status, 400);
    assert.equal(readFileSync(path, 'utf8'), updated);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

test('accent button tone survives TOML edits alongside the button appearance', () => {
  const source = '[theme]\nbutton_style = "flat" # shape\n[theme.colors]\naccent = "#5EE7FE"\n';
  const changed = patchThemeConfig(source, { accentButtonTone: 'light', colors: {} });
  assert.equal(changed, '[theme]\nbutton_style = "flat" # shape\naccent_button_tone = "light"\n[theme.colors]\naccent = "#5EE7FE"\n');
  assert.equal(patchThemeConfig(changed, { accentButtonTone: 'light', colors: {} }), changed);
});

test('contrast curves track the reachable WCAG thresholds across saturation', () => {
  assert.equal(contrastRatio('#FFFFFF', '#000000'), 21);
  assert.ok(contrastRatio('#777777', '#FFFFFF') < 4.5);
  assert.ok(contrastRatio('#767676', '#FFFFFF') > 4.5);
  assert.equal(hueOf('#00FFFF'), 180);
  const red = contrastContours(0, '#000000', 4.5);
  assert.ok(red.dark.every((point) => point === 100));
  assert.ok(red.light[0] > 50 && red.light[100] > 0 && red.light[100] < 10);
  const blue = contrastContours(240, '#000000', 7);
  assert.equal(blue.light[100], 0);
  const both = contrastContours(0, '#757575', 4.5);
  assert.ok(both.light[0] > 0 && both.dark[0] < 100 && both.dark[0] > both.light[0]);
});
