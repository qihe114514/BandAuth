import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { cp, mkdir, mkdtemp, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const cli = fileURLToPath(new URL('./cli.mjs', import.meta.url));
const gallery = fileURLToPath(new URL('../examples/gallery/', import.meta.url));
const library = fileURLToPath(new URL('../crates/aeris-ui', import.meta.url));
const devices = ['xiaomi-band-10', 'xiaomi-band-11'];

async function until(check, timeout = 20_000) {
  const end = Date.now() + timeout;
  do {
    const value = await check();
    if (value) return value;
    await delay(80);
  } while (Date.now() < end);
  assert.fail('Timed out waiting for the preview or build');
}

async function prepareGallery(directory) {
  for (const name of ['src', 'assets', 'fonts', 'Canopus.toml', 'build.rs', 'Cargo.lock']) {
    await cp(join(gallery, name), join(directory, name), { recursive: true });
  }
  const manifest = (await readFile(join(gallery, 'Cargo.toml'), 'utf8'))
    .replace('"../../crates/aeris-ui"', JSON.stringify(library));
  const template = await readFile(join(gallery, 'aeris.config.toml'), 'utf8');
  const config = join(directory, 'aeris.config.toml');
  function configure(accent = '#0091FF', enabled = 'true') {
    return writeFile(config, template.replace('#0091FF', accent).replace('hot_reload = true', 'hot_reload = ' + enabled)
      .replace('agent_cli = false', 'agent_cli = true').replace('mcp = false', 'mcp = true'));
  }
  await writeFile(join(directory, 'Cargo.toml'), manifest);
  return { config, configure };
}

test('Workbench keeps both devices live during reload, rebuild and recovery', { timeout: 180_000 }, async () => {
  const directory = await mkdtemp(join(tmpdir(), 'aeris-reload-test-'));
  let server, browser, exited;
  const logs = [];
  try {
    const { config, configure } = await prepareGallery(directory);
    await configure();
    function startServer() {
      server = spawn(process.execPath, [cli, config], {
        env: { ...process.env, AERIS_DEVBOX_PORT: '0', NO_COLOR: '1' },
        stdio: ['ignore', 'pipe', 'pipe'],
      });
      exited = once(server, 'exit');
      server.stderr.on('data', (chunk) => logs.push(String(chunk)));
      return Promise.race([
        (async () => {
          for await (const line of createInterface({ input: server.stdout })) {
            const address = line.match(/http:\/\/127\.0\.0\.1:\d+/);
            if (address) return address[0];
          }
          assert.fail('Workbench did not publish its address');
        })(),
        exited.then(() => assert.fail('Workbench exited during startup')),
      ]);
    }
    const origin = await startServer();
    const project = () => fetch(origin + '/devbox-project.json').then((response) => response.json());
    const buildAfter = (build) => until(async () => {
      const next = await project();
      assert.notEqual(next.status, 'failed', next.logs.at(-1)?.text);
      return next.status === 'ready' && next.publishedBuildId > build && next;
    }, 60_000);
    const initial = await buildAfter(0);
    const previewDevices = initial.devices.map(({ id }) => id);
    browser = await chromium.launch();
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(10_000);
    await page.route('https://cdn.cnbj1.fds.api.mi-img.com/**', (route) => route.abort());
    await page.goto(origin);

    const iframe = (device, workbench = page) => workbench.locator('iframe:not([data-staging])[src*="device=' + device + '"]');
    async function frame(device, workbench = page) {
      const element = await iframe(device, workbench).elementHandle();
      const result = await element.contentFrame();
      await result.waitForFunction(() => window.aerisDebugger?.snapshot());
      return result;
    }
    const source = (device) => iframe(device).getAttribute('src');
    const toolbar = (name) => page.locator('.debug-toolbar').getByRole('button', { name, exact: true });
    async function published(build) {
      await until(async () => {
        const errors = await page.locator('.debug-update[role=alert]').allTextContents();
        assert.deepEqual(errors, []);
        const urls = await Promise.all(devices.map(source));
        return urls.every((url) => new URL(url, origin).searchParams.get('workbenchBuild') === String(build));
      });
    }
    const state = async (device) => {
      const preview = await frame(device);
      return until(() => preview.evaluate(() => window.aerisReload.capture()?.state));
    };
    const node = async (preview, value, component) => preview.evaluate(({ value, component }) =>
      window.aerisDebugger.snapshot().nodes.find((item) => !item.hidden
        && (!value || item.value === value) && (!component || item.component === component)), { value, component });
    async function point(preview, x, y) {
      const canvas = preview.locator('canvas');
      const box = await canvas.boundingBox();
      const { width, height } = await canvas.evaluate((element) => ({ width: element.width, height: element.height }));
      return [box.x + (x + 0.5) * box.width / width, box.y + (y + 0.5) * box.height / height];
    }
    const panels = await browser.newPage({ viewport: { width: 1440, height: 960 }, colorScheme: 'dark' });
    try {
      await panels.route('https://cdn.cnbj1.fds.api.mi-img.com/**', (route) => route.abort());
      await panels.goto(origin);
      const preview = await frame(devices[0], panels);
      const tab = (name) => panels.locator('.debug-inspector').getByRole('button', { name, exact: true });
      const layerRows = panels.locator('.debug-layer-row');
      const scene = panels.locator('.debug-layer-scene');
      const shapes = scene.locator('.debug-layer-outline');
      const details = panels.getByRole('region', { name: '图层元素详情' });
      const start = tab('开始录制'), stop = tab('停止录制');
      const metrics = () => preview.evaluate(() => window.aerisDebugger.performance.read());
      await tab('图层').click();
      await until(() => shapes.count());
      assert.match(await layerRows.last().innerText(), /^lv_screen\b/);
      assert.match(await scene.locator('.debug-layer-plane').first().getAttribute('transform'), /^matrix\(1 0 0 1 /);
      const zoomButton = tab('图层缩放');
      const mainZoom = panels.getByRole('button', { name: '缩放', exact: true });
      const zoomGroup = scene.locator('.debug-layer-origin > g');
      const zoomScale = () => zoomGroup.evaluate((element) => element.getScreenCTM().a);
      const buttonWidth = (await zoomButton.boundingBox()).width;
      assert.equal(await zoomScale(), .5);
      await scene.focus();
      await panels.keyboard.press('Control+Equal');
      await until(async () => Math.abs(await zoomScale() - .6) < 1e-6 && (await zoomButton.boundingBox()).width > buttonWidth + 20);
      assert.equal(await zoomButton.textContent(), '120.0%');
      assert.equal(await mainZoom.textContent(), '100.0%');
      await panels.keyboard.press('Control+Minus');
      await until(async () => await zoomScale() === .5);

      const area = await scene.boundingBox();
      const anchor = { x: Math.round(area.x + area.width * .62), y: Math.round(area.y + area.height * .6) };
      const anchorInView = () => zoomGroup.evaluate((element, { x, y }) => {
        const point = new DOMPoint(x, y).matrixTransform(element.getScreenCTM().inverse());
        return { x: point.x, y: point.y };
      }, anchor);
      const target = await anchorInView();
      await panels.mouse.move(anchor.x, anchor.y);
      await panels.keyboard.down('Control');
      await panels.mouse.wheel(0, -40);
      await panels.keyboard.up('Control');
      await until(async () => Math.abs(await zoomScale() - .5 * Math.exp(.4)) < 1e-6);
      const anchored = await anchorInView();
      assert(Math.hypot(anchored.x - target.x, anchored.y - target.y) < 1);
      await panels.keyboard.press('Control+0');
      await until(async () => await zoomScale() === .5);
      await scene.evaluate((element, { x, y }) => {
        for (const [name, scale] of [['gesturestart', 1], ['gesturechange', 1.5], ['gestureend', 1.5]]) {
          element.dispatchEvent(Object.assign(new MouseEvent(name, { clientX: x, clientY: y, bubbles: true, cancelable: true }), { scale }));
        }
      }, anchor);
      await until(async () => await zoomScale() === .75);
      await zoomButton.click();
      const zoomMenu = panels.getByRole('dialog', { name: '图层缩放', exact: true });
      await zoomMenu.getByRole('button', { name: '缩放至 50%', exact: true }).click();
      await until(async () => await zoomScale() === .25);
      await scene.focus();
      await panels.keyboard.press('Control+0');
      await until(async () => await zoomGroup.getAttribute('transform') === 'translate(0 0) scale(0.5)');
      await mainZoom.focus();
      await panels.keyboard.press('Control+Equal');
      await until(async () => await mainZoom.textContent() === '120.0%');
      assert.equal(await zoomScale(), .5);
      await panels.keyboard.press('Control+0');
      await until(async () => await mainZoom.textContent() === '100.0%');

      const circle = scene.locator('ellipse[data-shape=circle]').first();
      const id = await circle.getAttribute('data-layer-id');
      const circleRow = layerRows.and(panels.locator(`[data-node-id="${id}"]`));
      await circleRow.click();
      assert.equal(await circle.getAttribute('data-selected'), 'true');
      assert.equal(await panels.locator('.debug-layer-highlight [data-layer-id]').getAttribute('data-layer-id'), id);
      await details.getByRole('button', { name: '查看布局' }).click();
      await details.getByText('内容区尺寸', { exact: true }).waitFor();

      const center = await circle.evaluate((element) => {
        const { x, y } = new DOMPoint(element.cx.baseVal.value, element.cy.baseVal.value).matrixTransform(element.getScreenCTM());
        return { x, y, target: document.elementFromPoint(x, y)?.getAttribute('data-layer-id') };
      });
      assert.equal(center.target, id);
      await layerRows.last().click();
      await panels.mouse.click(center.x, center.y);
      await until(async () => await circleRow.getAttribute('aria-pressed') === 'true');
      const root = await shapes.first().getAttribute('data-layer-id');
      const front = await shapes.last().getAttribute('data-layer-id');
      const rotate = (key, presses) => scene.evaluate((surface, { key, presses }) => {
        for (let i = 0; i < presses; i++) surface.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
      }, { key, presses });
      for (const key of ['ArrowRight', 'ArrowUp']) {
        await rotate(key, 30);
        await until(async () => await shapes.first().getAttribute('data-layer-id') === front);
        await rotate(key, 30);
        await until(async () => await shapes.first().getAttribute('data-layer-id') === root);
      }
      await tab('重置图层视角').click();

      await tab('性能').click();
      const beforeIdle = (await until(metrics)).submissions;
      await start.click();
      await delay(420);
      await stop.click();
      const before = (await metrics()).submissions;
      if (before === beforeIdle) await panels.getByText('录制期间没有发生绘制。', { exact: true }).waitFor();
      await start.click();
      await tab('图层').click();
      async function showGalleryPage(index) {
        const dot = await preview.evaluate((index) => window.aerisDebugger.snapshot().nodes
          .filter((item) => item.component === 'AerisUI.PageIndicatorDot').sort((a, b) => a.x - b.x)[index], index);
        await panels.mouse.click(...await point(preview, dot.x + dot.width / 2, dot.y + dot.height / 2));
      }
      await showGalleryPage(1);
      const capsule = await until(async () => await preview.evaluate(() => {
        const { nodes, width } = window.aerisDebugger.snapshot();
        const text = nodes.find((item) => item.value === 'Regular Button' && item.x >= 0 && item.x < width / 2);
        return text && { text, button: nodes.find((item) => item.id === text.parent) };
      }));
      const rounded = scene.locator(`rect[data-layer-id="${capsule.button.id}"]`);
      await rounded.waitFor();
      assert.equal(Number(await rounded.getAttribute('rx')), capsule.button.height / 2);
      assert.equal(await scene.locator(`rect[data-layer-id="${capsule.text.id}"]`).getAttribute('rx'), '0');
      await preview.evaluate((id) => window.Module._gallery_inspect_backdrop_blur(id, 6), capsule.button.id);
      const custom = rounded.locator('xpath=ancestor::*[contains(@class, "debug-layer-plane")]');
      const customBlur = custom.locator('.debug-layer-backdrop-filter');
      await customBlur.waitFor();
      assert.equal(await customBlur.evaluate((element) => getComputedStyle(element).backdropFilter), 'blur(6px)');
      assert(await custom.locator(`.debug-layer-backdrop-edge[rx="${capsule.button.height / 2}"]`).count());
      await preview.evaluate((id) => window.Module._gallery_inspect_backdrop_blur(id, 0), capsule.button.id);
      await customBlur.waitFor({ state: 'detached' });
      await delay(450);
      await tab('性能').click();
      await stop.click();
      const timeline = panels.getByRole('region', { name: '性能录制结果' });
      const scrubber = timeline.getByRole('slider', { name: /绘制样本/ });
      await scrubber.waitFor();
      const lastSample = Number(await scrubber.getAttribute('aria-valuemax'));
      assert(lastSample > 0);
      await scrubber.press('End');
      assert.equal(Number(await scrubber.getAttribute('aria-valuenow')), lastSample);
      await scrubber.press('Home');
      assert.equal(await scrubber.getAttribute('aria-valuenow'), '0');
      await until(async () => Number(await panels.locator('[data-metric=submissions]').innerText()) === (await metrics()).submissions);

      await tab('图层').click();
      await showGalleryPage(2);
      const dialog = await until(async () => {
        const label = await node(preview, 'Open Dialog');
        return label?.x === 171 ? label : undefined;
      });
      await panels.mouse.click(...await point(preview, dialog.x + dialog.width / 2, dialog.y + dialog.height / 2));
      const blur = scene.locator('.debug-layer-backdrop-filter');
      await blur.waitFor();
      const blurStyle = await blur.evaluate((element) => {
        const style = getComputedStyle(element);
        return { filter: style.backdropFilter, background: style.backgroundColor };
      });
      assert.match(blurStyle.filter, /^blur\([\d.]+px\)$/);
      assert.equal(blurStyle.background, 'rgba(0, 0, 0, 0)');
      await layerRows.filter({ hasText: '背景模糊' }).click();
      assert.match(await details.locator('.debug-detail-header').innerText(), /背景模糊/);
      const cancel = await node(preview, 'Cancel');
      await panels.mouse.click(...await point(preview, cancel.x + cancel.width / 2, cancel.y + cancel.height / 2));
      await blur.waitFor({ state: 'detached' });
      const overlayButton = await node(preview, 'Neutral');
      await panels.mouse.click(...await point(preview, overlayButton.x + overlayButton.width / 2, overlayButton.y + overlayButton.height / 2));
      const overlayBackdrop = await until(() => preview.evaluate(() => {
        const { layerNodes } = window.aerisDebugger.snapshot({ layers: true });
        const surface = layerNodes.find((item) => item.component === 'AerisUI.ConfirmationOverlay' && !item.hidden);
        return surface && layerNodes.find((item) => item.parent === surface.id && item.layerGeometry?.backdrop);
      }));
      const overlayPlane = scene.locator(`[data-layer-id="${overlayBackdrop.id}"]`)
        .locator('xpath=ancestor::*[contains(@class, "debug-layer-plane")]');
      await overlayPlane.locator('.debug-layer-backdrop-filter').waitFor();
      assert(await overlayPlane.locator('.debug-layer-backdrop-edge[rx="40"]').count());

      await tab('性能').click();
      await start.click();
      await panels.getByRole('button', { name: '小米手环 11', exact: true }).click();
      await timeline.getByText('预览已切换，录制已结束', { exact: true }).waitFor();
      await tab('图层').click();
      await details.getByText('选择图层以查看元素详情', { exact: true }).waitFor();
      await tab('性能').click();
      await start.click();
      const secondPreview = await frame(devices[1], panels);
      await secondPreview.evaluate(() => window.Module.galleryError());
      await timeline.getByText('预览运行失败，录制已结束', { exact: true }).waitFor();
      await until(async () => await panels.locator('[data-metric=duration]').innerText() === '—');
    } finally {
      await panels.close();
    }
    const settings = page.locator('.debug-preview-menu');
    async function openSettings() {
      if (!await settings.isVisible()) await page.getByRole('button', { name: '设置', exact: true }).click();
      await settings.waitFor();
    }
    async function closeSettings() {
      if (!await settings.isVisible()) return;
      await page.mouse.click(4, 70);
      await settings.waitFor({ state: 'hidden' });
    }
    async function control(label) {
      await openSettings();
      await settings.getByRole('button', { name: label, exact: true }).click();
    }
    const switchFor = (name) => settings.getByRole('switch', { name, exact: true });
    async function setSwitch(name, enabled) {
      await openSettings();
      const toggle = switchFor(name);
      await until(() => toggle.isEnabled());
      if (await toggle.getAttribute('aria-checked') !== String(enabled)) await toggle.click();
      await until(async () => await toggle.getAttribute('aria-checked') === String(enabled));
    }
    await openSettings();
    const originalConfig = await readFile(config, 'utf8');
    for (const name of ['Agent CLI', 'MCP']) {
      await until(async () => await switchFor(name).getAttribute('aria-checked') === 'true');
      await setSwitch(name, false);
    }
    assert.equal(await readFile(config, 'utf8'), originalConfig);
    await page.reload();
    await openSettings();
    for (const name of ['Agent CLI', 'MCP']) {
      await until(() => switchFor(name).isEnabled());
      assert.equal(await switchFor(name).getAttribute('aria-checked'), 'false');
    }
    await closeSettings();

    const first = await frame(devices[0]), second = await frame(devices[1]);
    assert.equal((await first.locator('canvas').boundingBox()).width, 168);
    const entry = await node(first, 'Input Controls');
    await page.mouse.click(...await point(first, entry.x + entry.width / 2, entry.y + entry.height / 2));
    await first.waitForFunction(() => {
      const nodes = window.aerisDebugger.snapshot().nodes;
      return nodes.some((item) => !item.hidden && item.component === 'AerisUI.NumericWheel')
        && !nodes.some((item) => !item.hidden && item.component === 'AerisUI.RouteShield');
    });
    const wheel = await node(first, '', 'AerisUI.NumericWheelColumn');
    await page.mouse.move(...await point(first, wheel.x + wheel.width / 2, wheel.y + wheel.height / 2));
    await page.mouse.wheel(0, 100);
    const firstState = await state(devices[0]);
    assert(firstState.states.some((item) => item.path.at(-1)[1] === 'Month' && item.state !== 3));
    await page.mouse.move(...await point(second, 140, 250));
    await page.mouse.wheel(0, 160);
    const secondState = await state(devices[1]);
    assert(secondState.states.some((item) => item.scroll?.[1] > 0));

    const originalTitle = await node(first, 'Input Controls', 'AerisUI.HeaderTitle');
    await configure('#CC55AA');
    const automatic = await buildAfter(initial.publishedBuildId);
    await published(automatic.publishedBuildId);
    const newTitle = await node(await frame(devices[0]), 'Input Controls', 'AerisUI.HeaderTitle');
    assert.notEqual(newTitle.foreground, originalTitle.foreground);
    assert.deepEqual(await state(devices[0]), firstState);
    assert.deepEqual(await state(devices[1]), secondState);

    const beforeManual = await source(devices[0]);
    await control('重载');
    await until(async () => await source(devices[0]) !== beforeManual);
    assert.deepEqual(await state(devices[0]), firstState);

    const beforeReloadAll = await Promise.all(previewDevices.map(source));
    await closeSettings();
    await toolbar('重载全部设备').click();
    await until(async () => {
      const urls = await Promise.all(previewDevices.map(source));
      return urls.every((url, index) => url !== beforeReloadAll[index]);
    });
    assert.deepEqual(await state(devices[0]), firstState);
    assert.deepEqual(await state(devices[1]), secondState);

    for (const label of ['重新构建', '清理构建缓存']) {
      const before = await project();
      await control(label);
      const next = await buildAfter(before.publishedBuildId);
      await published(next.publishedBuildId);
      assert.deepEqual(await state(devices[0]), firstState);
      assert.deepEqual(await state(devices[1]), secondState);
    }

    async function autoRefresh(enabled) {
      await setSwitch('保存后自动刷新', enabled);
      await closeSettings();
    }
    await autoRefresh(false);
    const paused = await project(), retainedSources = await Promise.all(devices.map(source));
    await configure('#CC44AA');
    const pausedBuild = await buildAfter(paused.publishedBuildId);
    await delay(400);
    assert.deepEqual(await Promise.all(devices.map(source)), retainedSources);
    await control('重载');
    await until(async () => new URL(await source(devices[0]), origin).searchParams.get('workbenchBuild') === String(pausedBuild.publishedBuildId));
    assert.deepEqual(await state(devices[0]), firstState);
    assert.equal(await source(devices[1]), retainedSources[1]);
    await autoRefresh(true);

    const beforeRace = await project();
    let release;
    const held = new Promise((done) => { release = done; });
    let requested = false;
    const delayOlder = async (route) => {
      const build = new URL(route.request().url()).searchParams.get('workbenchBuild');
      if (Number(build) === beforeRace.publishedBuildId + 1) {
        requested = true;
        await held;
      }
      await route.continue().catch(() => {});
    };
    await page.route('**/preview.html?**', delayOlder);
    try {
      const shown = await source(devices[0]);
      await configure('#AA55AA');
      const older = await buildAfter(beforeRace.publishedBuildId);
      await until(() => requested);
      await configure('#AA33AA');
      const latest = await buildAfter(older.publishedBuildId);
      assert.equal(await source(devices[0]), shown);
      await published(latest.publishedBuildId);
      assert.deepEqual(await state(devices[0]), firstState);
    } finally {
      release();
      await page.unroute('**/preview.html?**', delayOlder);
    }

    const lastGood = await project(), oldSource = await source(devices[0]);
    await configure('#CC55AA', '"invalid"');
    await page.getByText('由于构建失败，当前预览未刷新').waitFor();
    const issueDialog = page.locator('.debug-issue-dialog');
    await issueDialog.waitFor();
    assert.match(await issueDialog.innerText(), /项目配置/);
    await page.keyboard.press('Escape');
    await issueDialog.waitFor({ state: 'hidden' });
    assert.equal(await source(devices[0]), oldSource);
    const failCandidate = (route) => new URL(route.request().url()).searchParams.has('staged')
      ? route.fulfill({ contentType: 'text/html', body: '<canvas id="gallery"></canvas><script>window.aerisReload={restore(){throw new Error("新版应用启动失败")}};</script>' })
      : route.continue();
    await page.route('**/preview.html?**', failCandidate);
    await configure('#BB44AA');
    await until(async () => (await project()).publishedBuildId > lastGood.publishedBuildId);
    await page.getByText(/新版尚未切换。新版应用启动失败/).waitFor();
    assert.equal(await source(devices[0]), oldSource);
    const retained = await frame(devices[0]);
    await retained.locator('canvas').evaluate((element) => { element.tabIndex = 0; element.focus(); });
    await page.keyboard.press('Escape');
    await retained.waitForFunction(() => !window.aerisDebugger.snapshot().nodes.some((item) =>
      !item.hidden && item.component === 'AerisUI.NumericWheel'));
    await page.unroute('**/preview.html?**', failCandidate);

    await page.getByRole('button', { name: '从首页启动新版' }).click();
    const loaded = await frame(devices[0]);
    assert.equal(await node(loaded, '', 'AerisUI.NumericWheel'), undefined);
    const beforeDisabled = await project(), enabledSource = await source(devices[0]);
    await configure('#B044CC', 'false');
    const disabled = await buildAfter(beforeDisabled.publishedBuildId);
    assert.equal(disabled.hotReload, false);
    await openSettings();
    await until(async () => await switchFor('热重载').getAttribute('aria-checked') === 'false');
    assert.equal(await source(devices[0]), enabledSource);
    await closeSettings();
    const beforeColdBuild = await Promise.all(previewDevices.map(source));
    await toolbar('重新构建全部设备').click();
    const coldBuild = await buildAfter(disabled.publishedBuildId);
    assert.equal(coldBuild.publishedBuildId, disabled.publishedBuildId + 1);
    await until(async () => {
      const urls = await Promise.all(previewDevices.map(source));
      return urls.every((url, index) => url !== beforeColdBuild[index] && !new URL(url, origin).searchParams.has('staged'));
    });
    const cold = await frame(devices[0]);
    const coldEntry = await node(cold, 'Input Controls');
    await page.mouse.click(...await point(cold, coldEntry.x + coldEntry.width / 2, coldEntry.y + coldEntry.height / 2));
    await until(() => node(cold, '', 'AerisUI.NumericWheel'));
    await setSwitch('热重载', true);
    await control('重载');
    await until(async () => new URL(await source(devices[0]), origin).searchParams.has('staged'));
    assert(await node(await frame(devices[0]), '', 'AerisUI.NumericWheel'));
    assert((await readFile(config, 'utf8')).includes('hot_reload = false'));

    await closeSettings();
    const inspector = page.locator('.debug-inspector');
    const hasScrollPane = async (role, name) => {
      const viewport = inspector.getByRole(role, { name, exact: true });
      await viewport.waitFor();
      assert.equal(await viewport.getAttribute('data-cl-slot'), 'scroll-area-viewport');
    };
    await hasScrollPane('region', 'LVGL 对象树');
    await hasScrollPane('region', '对象详情内容');
    assert.equal(await inspector.getByText('渲染引擎', { exact: true }).count(), 0);
    await inspector.getByRole('button', { name: /^控制台/ }).click();
    await hasScrollPane('region', '日志输出');
    await hasScrollPane('navigation', '日志类别');
    await inspector.getByRole('button', { name: '源代码', exact: true }).click();
    await hasScrollPane('navigation', '项目文件');
    await hasScrollPane('group', '已打开的文件');
    await hasScrollPane('region', 'src/gallery.rs');
    await inspector.getByRole('button', { name: '图层', exact: true }).click();
    await hasScrollPane('region', '图层列表');
    await inspector.getByRole('button', { name: '性能', exact: true }).click();
    await hasScrollPane('region', '性能内容');

    await page.setViewportSize({ width: 1000, height: 580 });
    await openSettings();
    await settings.getByRole('button', { name: '清理构建缓存', exact: true }).hover();
    const hint = page.getByRole('tooltip', { name: '清理构建缓存' });
    await hint.waitFor();
    assert(await hint.evaluate((element) => {
      const glass = getComputedStyle(element.querySelector('.debug-tooltip-glass'));
      const fill = getComputedStyle(element.querySelector('.debug-tooltip-fill'));
      return glass.clipPath !== 'none' && glass.clipPath === fill.clipPath && glass.backdropFilter.includes('blur');
    }));
    await settings.getByText('设备、应用与版本', { exact: true }).click();
    await settings.getByText('工具链', { exact: true }).click();
    const scroll = settings.getByRole('region', { name: '设置内容' });
    assert.equal(await scroll.getAttribute('data-cl-slot'), 'scroll-area-viewport');
    await scroll.evaluate((element) => { element.scrollTop = 0; });
    await until(() => scroll.evaluate((element) => getComputedStyle(element).maskImage.includes('linear-gradient')));
    for (let step = 0; step < 8; step++) {
      const box = await scroll.boundingBox();
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.wheel(0, 260);
      await delay(65);
    }
    assert(await settings.getByText('Emscripten', { exact: true }).evaluate((element) => {
      const row = element.getBoundingClientRect();
      const viewport = element.closest('[data-cl-slot=scroll-area-viewport]').getBoundingClientRect();
      return row.top >= viewport.top && row.bottom <= viewport.bottom;
    }));

    server.kill('SIGTERM');
    await exited;
    await page.goto(await startServer());
    await openSettings();
    for (const [label, expected] of [['Agent CLI', 'true'], ['MCP', 'true'], ['热重载', 'false']]) {
      await until(() => switchFor(label).isEnabled());
      assert.equal(await switchFor(label).getAttribute('aria-checked'), expected);
    }
  } catch (error) {
    error.message += '\n' + logs.join('').slice(-2500);
    throw error;
  } finally {
    await browser?.close();
    if (server) {
      server.kill('SIGTERM');
      await exited;
    }
    await rm(directory, { recursive: true, force: true });
  }
});

test('Workbench diagnoses builds and runtime errors and reconnects', { timeout: 180_000 }, async () => {
  const directory = await mkdtemp(join(tmpdir(), 'aeris-diagnostics-test-'));
  let server, browser, exited;
  const logs = [];
  try {
    const { config, configure } = await prepareGallery(directory);
    await configure('#0091FF', 'false');
    function startServer(port = 0) {
      server = spawn(process.execPath, [cli, config], {
        env: { ...process.env, AERIS_DEVBOX_PORT: String(port), NO_COLOR: '1' },
        stdio: ['ignore', 'pipe', 'pipe'],
      });
      exited = once(server, 'exit');
      server.stderr.on('data', (chunk) => logs.push(String(chunk)));
      return Promise.race([
        (async () => {
          for await (const line of createInterface({ input: server.stdout })) {
            const address = line.match(/http:\/\/127\.0\.0\.1:\d+/);
            if (address) return address[0];
          }
          assert.fail('Workbench did not publish its address');
        })(),
        exited.then(() => assert.fail('Workbench exited during startup')),
      ]);
    }
    const origin = await startServer();
    const project = () => fetch(origin + '/devbox-project.json').then((response) => response.json());
    const buildAfter = (build) => until(async () => {
      const next = await project();
      return next.status === 'ready' && next.publishedBuildId > build && next;
    }, 60_000);
    await buildAfter(0);
    browser = await chromium.launch();
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, permissions: ['clipboard-read', 'clipboard-write'] });
    page.setDefaultTimeout(10_000);
    await page.route('https://cdn.cnbj1.fds.api.mi-img.com/**', (route) => route.abort());
    await page.goto(origin);

    const iframe = (device, workbench = page) => workbench.locator('iframe:not([data-staging])[src*="device=' + device + '"]');
    async function frame(device, workbench = page) {
      const element = await iframe(device, workbench).elementHandle();
      const result = await element.contentFrame();
      await result.waitForFunction(() => window.aerisDebugger?.snapshot(), undefined, { timeout: 30_000 });
      return result;
    }
    const source = (device) => iframe(device).getAttribute('src');
    const toolbar = (name) => page.locator('.debug-toolbar').getByRole('button', { name, exact: true });
    await frame(devices[0]);
    await frame(devices[1]);
    const issueDialog = page.locator('.debug-issue-dialog');
    const inspector = page.locator('.debug-inspector');
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const rust = join(directory, 'src/browser.rs');
    const originalRust = await readFile(rust, 'utf8');
    const beforeDiagnostics = await project();
    await writeFile(rust, originalRust + '\nconst DEVBOX_FIRST: u8 = "first";\n'
      + 'fn DEVBOX_SECOND() {\n    use aeris_ui::device::page as devbox_buttons;\n'
      + '    unsafe { devbox_buttons::button_with_options(); }\n}\n');
    await issueDialog.waitFor();
    await issueDialog.getByRole('tab', { name: '错误 2' }).waitFor();
    const failedBuild = await project();
    const { canopus, aerisUi } = failedBuild.diagnosticProject;
    assert.match(canopus, /^\d+\.\d+\.\d+/);
    assert.match(aerisUi, /^\d+\.\d+\.\d+/);
    const projectHeader = issueDialog.locator('.debug-issue-project');
    await projectHeader.getByText(beforeDiagnostics.title, { exact: true }).waitFor();
    await projectHeader.getByText(`Canopus SDK ${canopus}`, { exact: true }).waitFor();
    await projectHeader.getByText(`Aeris UI ${aerisUi}`, { exact: true }).waitFor();
    const buildErrors = failedBuild.diagnostics.errors;
    assert.deepEqual(buildErrors.map(({ location }) => [location.root, location.file]),
      [['app', 'src/browser.rs'], ['app', 'src/browser.rs']]);
    const activeFace = issueDialog.locator('.debug-issue-face:not([inert])');
    await activeFace.locator('.debug-issue-file').getByText(/src\/browser.rs:\d+:\d+/).waitFor();
    const detailsScroll = activeFace.getByRole('region', { name: '诊断详情' });
    assert.equal(await detailsScroll.locator('.cl-scroll-edge[data-edge="block-end"] .cl-scroll-edge-layer').count(), 3);
    assert.equal(await detailsScroll.locator('.debug-issue-scroll-body').evaluate((element) =>
      getComputedStyle(element).padding), '0px 12px 22px');
    const repair = activeFace.getByRole('region', { name: '可能的修复方式' });
    await repair.getByText(/预期类型和实际类型/).waitFor();
    assert.equal(await repair.getByText('相关 AerisUI 组件或 API').count(), 0);
    const frameRows = activeFace.locator('.debug-issue-frame > div');
    assert.equal(await frameRows.count(), 9);
    const highlight = frameRows.filter({ has: page.locator('.debug-issue-caret') });
    assert.equal(await highlight.count(), 1);
    assert.equal(await highlight.evaluate((element) => getComputedStyle(element).opacity), '1');
    assert.equal(await frameRows.first().evaluate((element) => getComputedStyle(element).opacity), '0.4');
    assert.equal(await issueDialog.evaluate((dialog) => document.activeElement.tagName), 'H2');
    assert.equal(await issueDialog.evaluate((dialog) => getComputedStyle(dialog).transitionDuration), '0s');
    const zoom = page.locator('.debug-toolbar .debug-zoom-trigger');
    const zoomBefore = await zoom.textContent();
    await page.keyboard.press('Control+Equal');
    assert.equal(await zoom.textContent(), zoomBefore);
    await issueDialog.getByRole('button', { name: '下一条诊断' }).click();
    await issueDialog.getByText('2/2', { exact: true }).waitFor();
    await repair.getByText('aeris_ui::device::page::button_with_options', { exact: true }).waitFor();
    await repair.getByText(/填写占位内容后替换为/).waitFor();
    assert(await activeFace.evaluate((face) => {
      const file = face.querySelector('.debug-issue-file');
      const note = face.querySelector('.debug-issue-note');
      const heading = face.querySelector('.debug-issue-repair h3');
      const contentLeft = (element) => element.getBoundingClientRect().left + parseFloat(getComputedStyle(element).paddingLeft);
      return [note, heading].every((element) => element && Math.abs(contentLeft(element) - contentLeft(file)) < 1);
    }));
    await issueDialog.getByRole('button', { name: '复制错误', exact: true }).click();
    await until(async () => (await page.evaluate(() => navigator.clipboard.readText())).includes('DEVBOX_SECOND'));
    await issueDialog.getByRole('button', { name: '复制提示词', exact: true }).click();
    await until(async () => (await page.evaluate(() => navigator.clipboard.readText())).includes('DEVBOX_FIRST'));
    const card = issueDialog.locator('.debug-issue-card');
    assert.equal(await card.evaluate((element) => {
      const rect = element.getBoundingClientRect();
      return Math.round(rect.left + rect.width / 2);
    }), 720);
    assert.deepEqual(await issueDialog.evaluate((element) => {
      const backdrop = getComputedStyle(element, '::backdrop');
      return [backdrop.backgroundColor, backdrop.backdropFilter];
    }), ['rgba(0, 0, 0, 0.72)', 'blur(8px)']);
    assert.equal(await card.locator('.debug-glass-material').count(), 0);
    assert.match(await activeFace.locator('h2').evaluate((element) => getComputedStyle(element).fontFamily), /Linoval Sans/);
    const codeFont = await activeFace.locator('.debug-issue-frame code').first().evaluate((element) => getComputedStyle(element).fontFamily);
    assert.match(codeFont, /monospace/);
    assert.doesNotMatch(codeFont, /Linoval Sans/);
    assert(await issueDialog.getByRole('button', { name: '关闭诊断' }).evaluate((button) => {
      const frame = button.parentElement.getBoundingClientRect(), rect = button.getBoundingClientRect();
      const isMac = /Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints < 2;
      return (rect.left + rect.width / 2 < frame.left + frame.width / 2) === isMac;
    }));
    const actions = issueDialog.locator('.debug-issue-actions');
    assert.deepEqual(await actions.getByRole('button').allTextContents(), ['复制错误', '复制提示词', '在源代码中查看']);
    assert(await actions.evaluate((element) => {
      const deck = element.parentElement.querySelector('.debug-issue-deck');
      return element.getBoundingClientRect().top >= deck.getBoundingClientRect().bottom;
    }));
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    const deck = card.locator('.card-stack');
    const front = deck.locator('.card-stack__card--front');
    const immediatePage = await deck.evaluate((element) => {
      element.closest('dialog').querySelector('button[aria-label="上一条诊断"]').click();
      return new Promise((resolve) => requestAnimationFrame(() => resolve({
        frontSelected: !!element.querySelector('.card-stack__card--front .debug-issue-face[data-deck-position="0"]'),
        movingCards: element.querySelectorAll('.card-stack__card--incoming, .card-stack__card--flyer').length,
      })));
    });
    assert.deepEqual(immediatePage, { frontSelected: true, movingCards: 0 });
    await issueDialog.getByText('1/2', { exact: true }).waitFor();
    await front.locator('.debug-issue-face:not([inert])').waitFor();

    // Drag the card header, leaving the code region available for text selection and scrolling.
    const handle = await front.locator('.debug-issue-header').boundingBox();
    await page.mouse.move(handle.x + handle.width / 2, handle.y + handle.height / 2);
    await page.mouse.down();
    await page.mouse.move(handle.x + handle.width / 2, handle.y + handle.height / 2 - 135, { steps: 10 });
    await page.mouse.up();
    await issueDialog.getByText('2/2', { exact: true }).waitFor();
    await front.locator('.debug-issue-face:not([inert])').waitFor();
    await deck.locator('.card-stack__card--flyer').waitFor({ state: 'detached' });
    assert(await deck.locator('.card-stack__card-visual').evaluateAll((elements) =>
      elements.every((element) => getComputedStyle(element).filter === 'none')));
    assert(await deck.locator('.card-stack__card:not(.card-stack__card--front)').evaluateAll((elements) =>
      elements.every((element) => getComputedStyle(element).visibility === 'hidden')));
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await issueDialog.getByRole('button', { name: '上一条诊断' }).click();
    await issueDialog.getByText('1/2', { exact: true }).waitFor();
    await front.locator('.debug-issue-face:not([inert])').waitFor();
    await page.mouse.click(1438, 480);
    await issueDialog.waitFor({ state: 'hidden' });
    const details = page.locator('.debug-update[role=alert]').getByRole('button', { name: /查看详情/ });
    await details.click();
    await page.setViewportSize({ width: 530, height: 740 });
    await until(async () => await deck.evaluate((element) => element.getBoundingClientRect().width < 530));
    await projectHeader.getByText(beforeDiagnostics.title, { exact: true }).waitFor();
    assert(await card.evaluate((element) => {
      const { left, right } = element.getBoundingClientRect();
      return left > 0 && right < innerWidth;
    }));
    await page.keyboard.press('Tab');
    assert(await issueDialog.evaluate((dialog) => dialog.contains(document.activeElement)));
    await page.keyboard.press('Escape');
    await issueDialog.waitFor({ state: 'hidden' });
    await until(() => details.evaluate((button) => document.activeElement === button));
    await details.click();
    await issueDialog.getByRole('button', { name: '在源代码中查看' }).click();
    await issueDialog.waitFor({ state: 'hidden' });
    await inspector.locator('.debug-source-line-highlight[data-line]').waitFor();

    const roots = (await project()).sourceRoots;
    const aeris = roots.find(({ label }) => label === 'aeris-ui');
    assert(aeris);
    assert.equal(await fetch(origin + '/devbox-source?' + new URLSearchParams({ root: aeris.id, file: 'src/devbox/mod.rs' }))
      .then((response) => response.status), 200);
    await symlink(rust, join(directory, 'src/diagnostic-link.rs'));
    await writeFile(join(directory, 'src/diagnostic-large.rs'), 'x'.repeat(1024 * 1024 + 1));
    await writeFile(join(directory, 'src/diagnostic-binary.rs'), Buffer.from([0, 255]));
    const readStatus = (file) => fetch(origin + '/devbox-source?' + new URLSearchParams({ file })).then((response) => response.status);
    assert.deepEqual(await Promise.all(['src/diagnostic-link.rs', '../Cargo.toml', 'src/diagnostic-large.rs',
      'src/diagnostic-binary.rs'].map(readStatus)), [404, 404, 413, 415]);

    const manifest = join(directory, 'Cargo.toml');
    const originalManifest = await readFile(manifest, 'utf8');
    const local = join(directory, 'diagnostic-helper');
    await mkdir(join(local, 'src'), { recursive: true });
    await writeFile(join(local, 'Cargo.toml'), '[package]\nname = "diagnostic-helper"\nversion = "0.1.0"\nedition = "2021"\n');
    await writeFile(join(local, 'src/lib.rs'), 'pub const CHECK: u8 = "dependency error";\n');
    await writeFile(rust, originalRust);
    await writeFile(manifest, originalManifest.replace('[dependencies]', '[dependencies]\ndiagnostic-helper = { path = "diagnostic-helper" }'));
    await issueDialog.getByText(/diagnostic-helper \/ src\/lib.rs:\d+:\d+/).waitFor();
    await issueDialog.getByRole('button', { name: '在源代码中查看' }).click();
    await inspector.getByRole('region', { name: 'src/lib.rs', exact: true }).waitFor();
    await inspector.locator('.debug-source-line-highlight[data-line="1"]').waitFor();
    await details.click();
    await issueDialog.waitFor();
    await writeFile(manifest, originalManifest);

    // The exported back callback makes a real Rust panic in only the chosen iframe.
    const panicRust = originalRust.replace(/(pub extern "C" fn aeris_devbox_back\(\) \{\n)[^}]*\n\}/,
      '$1    panic!("DEVBOX_TEST_PANIC");\n}');
    assert.notEqual(panicRust, originalRust);
    await writeFile(rust, panicRust
      + '\n#[deprecated(note = "DEVBOX_TEST_WARNING")]\nfn diagnostic_warning() {}\n'
      + '#[allow(dead_code)]\n#[warn(unused_variables)]\nfn trigger_warning() { let devbox_unused = 1; diagnostic_warning(); }\n');
    const panicBuild = await buildAfter(beforeDiagnostics.publishedBuildId);
    assert.equal(panicBuild.diagnostics.errors.length, 0);
    assert(panicBuild.diagnostics.warnings.some(({ message }) => message.includes('DEVBOX_TEST_WARNING')));
    await page.setViewportSize({ width: 1440, height: 960 });
    await issueDialog.waitFor({ state: 'hidden' });
    const warnings = page.getByRole('button', { name: /个警告/ });
    await warnings.click();
    await issueDialog.getByRole('tab', { name: /警告/ }).waitFor();
    const aerisPage = panicBuild.diagnostics.warnings.findIndex(({ message }) =>
      message.includes('aeris_ui::device::page::button_in'));
    assert(aerisPage >= 0);
    const turnPage = (button) => issueDialog.getByRole('button', { name: button }).click();
    for (let index = 0; index < aerisPage; index++) await turnPage('下一条诊断');
    await repair.getByText('aeris_ui::device::page::button_in', { exact: true }).waitFor();
    const advice = repair.getByText(/建议改用 page::button_with_options and ButtonOptions/);
    await advice.waitFor();
    assert.deepEqual(await advice.locator('code').allTextContents(), ['page::button_with_options', 'ButtonOptions']);
    const repairPage = panicBuild.diagnostics.warnings.findIndex(({ message }) => message.includes('devbox_unused'));
    assert(repairPage >= 0);
    const direction = repairPage < aerisPage ? '上一条诊断' : '下一条诊断';
    for (let index = 0; index < Math.abs(repairPage - aerisPage); index++) {
      await turnPage(direction);
    }
    await repair.locator('pre').getByText('_devbox_unused', { exact: true }).waitFor();
    await page.keyboard.press('Escape');
    const oldUrl = await source(devices[0]);
    await toolbar('重载全部设备').click();
    await until(async () => await source(devices[0]) !== oldUrl);
    const panicPreview = await frame(devices[0]);
    await panicPreview.evaluate(() => { try { window.Module._devbox_back(); } catch { /* Emscripten aborts after the hook. */ } });
    await page.getByText('当前设备出现运行错误', { exact: true }).waitFor();
    await details.click();
    await issueDialog.getByRole('heading', { name: 'DEVBOX_TEST_PANIC' }).waitFor();
    await until(() => issueDialog.getByRole('button', { name: '在源代码中查看' }).isEnabled());
    await page.keyboard.press('Escape');
    await page.locator('.debug-device-label').nth(1).click();
    await details.waitFor({ state: 'hidden' });
    await page.locator('.debug-device-label').nth(0).click();
    await details.waitFor();
    await writeFile(rust, originalRust);
    await buildAfter(panicBuild.publishedBuildId);
    await toolbar('重载全部设备').click();
    await details.waitFor({ state: 'hidden' });

    const failHeartbeat = (route) => route.abort();
    await page.route('**/devbox-ping', failHeartbeat);
    await page.getByText('DevBox 服务已断开', { exact: true }).waitFor();
    assert(await toolbar('重新构建全部设备').isDisabled());
    await page.unroute('**/devbox-ping', failHeartbeat);
    await page.getByRole('button', { name: '重试', exact: true }).click();
    await page.getByText('已重新连接', { exact: true }).waitFor();
    await until(() => toolbar('重新构建全部设备').isEnabled());

    const previousSession = (await project()).serverSessionId;
    server.kill('SIGTERM');
    await exited;
    await page.getByText('DevBox 服务已断开', { exact: true }).waitFor();
    assert.equal(await startServer(Number(new URL(origin).port)), origin);
    await until(() => toolbar('重载全部设备').isEnabled(), 60_000);
    assert.notEqual((await project()).serverSessionId, previousSession);
    await until(() => toolbar('重新构建全部设备').isEnabled(), 60_000);
  } catch (error) {
    error.message += '\n' + logs.join('').slice(-2500);
    throw error;
  } finally {
    await browser?.close();
    if (server) {
      server.kill('SIGTERM');
      await exited;
    }
    await rm(directory, { recursive: true, force: true });
  }
});
