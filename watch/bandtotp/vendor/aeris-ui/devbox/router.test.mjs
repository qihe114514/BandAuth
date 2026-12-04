import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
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
const EDGE = 'AerisUI.RouteEdge';
const SHIELD = 'AerisUI.RouteShield';
const WHEEL = 'AerisUI.NumericWheel';
const HEADER = 'AerisUI.HeaderBar';
const MODAL = 'AerisUI.ConfirmSliderDialog';

async function preview(browser, origin, device) {
  const page = await browser.newPage({ viewport: { width: 1450, height: 1000 } });
  await page.route('https://cdn.cnbj1.fds.api.mi-img.com/**', (route) => route.abort());
  await page.goto(origin);
  const iframe = await page.locator('iframe:not([data-staging])[src*="device=' + device + '"]').elementHandle();
  const frame = await iframe.contentFrame();
  const canvas = frame.locator('canvas');
  await frame.waitForFunction(() => window.aerisDebugger?.snapshot());
  const box = await canvas.boundingBox();
  const { width, height } = await canvas.evaluate((element) => ({ width: element.width, height: element.height }));
  const point = (x, y) => [box.x + (x + 0.5) * box.width / width, box.y + (y + 0.5) * box.height / height];
  const nodes = () => frame.evaluate(() => window.aerisDebugger.snapshot().nodes);
  const find = (name) => frame.waitForFunction((label) => window.aerisDebugger.snapshot().nodes
    .find((node) => !node.hidden && (node.value === label || node.component === label)), name)
    .then((handle) => handle.jsonValue());
  const waitHidden = (component) => frame.waitForFunction((name) => !window.aerisDebugger.snapshot().nodes
    .some((node) => !node.hidden && node.component === name), component);
  const click = (node) => page.mouse.click(...point(node.x + node.width / 2, node.y + node.height / 2));
  const scrollEntry = async (entry) => {
    await page.mouse.move(...point(entry.x + 50, entry.y + 24));
    await page.mouse.wheel(0, 35);
    await frame.waitForFunction(({ id, y }) => window.aerisDebugger.snapshot().nodes
      .some((node) => node.id === id && node.y < y - 15), entry);
    await delay(225);
  };
  const back = () => canvas.dispatchEvent('keydown', { key: 'Escape', bubbles: true });
  return { page, canvas, width, point, nodes, find, waitHidden, click, scrollEntry, back };
}

async function swipe(preview, fraction, dy = 0) {
  const { page, point, width } = preview;
  const edge = await preview.find(EDGE);
  const x = edge.x + Math.floor(edge.width / 2);
  const y = edge.y + Math.floor(edge.height / 2);
  await page.mouse.move(...point(x, y));
  await page.mouse.down();
  await page.mouse.move(...point(x + Math.floor(width * fraction), y + dy), { steps: 6 });
}

test('Gallery route modes and router lifecycle', { timeout: 180_000 }, async (t) => {
  const directory = await mkdtemp(join(tmpdir(), 'aeris-router-test-'));
  let server, exited, browser;
  try {
    for (const name of ['src', 'assets', 'fonts', 'Canopus.toml', 'build.rs', 'Cargo.lock', 'aeris.config.toml']) {
      await cp(join(gallery, name), join(directory, name), { recursive: true });
    }
    const manifest = (await readFile(join(gallery, 'Cargo.toml'), 'utf8'))
      .replace('"../../crates/aeris-ui"', JSON.stringify(library));
    await writeFile(join(directory, 'Cargo.toml'), manifest);
    const config = join(directory, 'aeris.config.toml');
    server = spawn(process.execPath, [cli, config], {
      env: { ...process.env, AERIS_DEVBOX_PORT: '0', NO_COLOR: '1' },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    exited = once(server, 'exit');
    const logs = [];
    server.stderr.on('data', (chunk) => logs.push(String(chunk)));
    const origin = await Promise.race([
      (async () => {
        for await (const line of createInterface({ input: server.stdout })) {
          const address = line.match(/http:\/\/127\.0\.0\.1:\d+/);
          if (address) return address[0];
        }
        assert.fail('DevBox did not publish its address');
      })(),
      exited.then(() => assert.fail(logs.join('\n'))),
    ]);
    let build = 0;
    async function nextBuild() {
      const deadline = Date.now() + 45_000;
      do {
        const state = await fetch(origin + '/devbox-project.json').then((response) => response.json());
        if (state.status === 'ready' && state.publishedBuildId > build) {
          build = state.publishedBuildId;
          return;
        }
        assert.notEqual(state.status, 'failed', state.logs.map(({ text }) => text).join(''));
        await delay(100);
      } while (Date.now() < deadline);
      assert.fail('Timed out waiting for the next DevBox build');
    }
    await nextBuild();
    browser = await chromium.launch();
    const band10 = 'xiaomi-band-10-pro';
    const navigation = join(directory, 'src', 'navigation.rs');
    const source = await readFile(navigation, 'utf8');

    await t.test('interactive drag, cancellation, modals and one-layer return on all profiles', async () => {
      for (const device of [band10, 'xiaomi-band-11', 'redmi-watch']) {
        const ui = await preview(browser, origin, device);
        try {
          const band11 = device === 'xiaomi-band-11';
          const label = band11 ? 'Inputs' : 'Input Controls';
          if (device === band10) await ui.scrollEntry(await ui.find(label));
          const entry = await ui.find(label);
          await ui.click(entry);
          await ui.find(EDGE);
          const wheel = await ui.find(WHEEL);
          if (band11) {
            await ui.click(await ui.find('Open slider'));
            await ui.find(MODAL);
            const edge = await ui.find(EDGE);
            await ui.page.mouse.move(...ui.point(edge.x + 4, 250));
            await ui.page.mouse.down();
            await ui.page.mouse.move(...ui.point(edge.x + 100, 250), { steps: 6 });
            await ui.page.mouse.up();
            await ui.find(MODAL);
            await ui.back();
            await ui.waitHidden(MODAL);
            assert.equal((await ui.find(WHEEL)).id, wheel.id);
          }

          await swipe(ui, 0.1);
          const dragging = await ui.nodes();
          assert(dragging.find((node) => node.id === wheel.id).x > wheel.x);
          const headers = dragging.filter((node) => node.component === HEADER && !node.hidden);
          assert.equal(headers.length, 2);
          assert(headers.every((node) => node.x === 0 && node.opacity > 0 && node.opacity < 255));
          await ui.page.mouse.up();
          await ui.find(EDGE);
          assert.equal((await ui.find(WHEEL)).x, wheel.x);

          await ui.canvas.evaluate((canvas) => {
            canvas.addEventListener('pointerdown', (event) => { canvas.dataset.testPointer = event.pointerId; }, { once: true });
          });
          await swipe(ui, 0.28);
          await ui.canvas.evaluate((canvas) => canvas.dispatchEvent(new PointerEvent('pointercancel', {
            pointerId: Number(canvas.dataset.testPointer), bubbles: true,
          })));
          await ui.page.mouse.up();
          await ui.find(EDGE);
          assert.equal((await ui.find(WHEEL)).id, wheel.id);
          assert.equal((await ui.find(WHEEL)).x, wheel.x);

          await swipe(ui, 0.01, 70);
          await ui.page.mouse.up();
          assert.equal((await ui.find(WHEEL)).x, wheel.x);

          await swipe(ui, 0.3);
          await ui.page.mouse.up();
          await ui.waitHidden(EDGE);
          await ui.back();
          await ui.back();
          await ui.waitHidden(WHEEL);
          const restored = await ui.find(label);
          assert.equal(restored.id, entry.id);
          assert.equal(restored.y, entry.y);
        } finally {
          await ui.page.close();
        }
      }
    });

    await t.test('release-only and system modes use the same Gallery entry', async () => {
      await writeFile(navigation, source.replace('SwipeBack::Interactive', 'SwipeBack::OnRelease'));
      await nextBuild();
      const ui = await preview(browser, origin, band10);
      try {
        const entry = await ui.find('Input Controls');
        await ui.click(entry);
        await ui.find(EDGE);
        const wheel = await ui.find(WHEEL);
        await swipe(ui, 0.28);
        assert.equal((await ui.find(WHEEL)).x, wheel.x);
        assert.equal((await ui.nodes()).filter((node) => node.component === HEADER && !node.hidden).length, 1);
        await ui.page.mouse.up();
        await ui.waitHidden(WHEEL);
        assert.equal((await ui.find('Input Controls')).id, entry.id);
      } finally {
        await ui.page.close();
      }
      await writeFile(navigation, source.replace('RouteMode::Custom(SwipeBack::Interactive)', 'RouteMode::System'));
      await nextBuild();
      const system = await preview(browser, origin, band10);
      try {
        const entry = await system.find('Input Controls');
        await system.click(entry);
        await system.find(WHEEL);
        await system.waitHidden(EDGE);
        await system.back();
        await system.waitHidden(WHEEL);
        assert.equal((await system.find('Input Controls')).id, entry.id);
      } finally {
        await system.page.close();
      }
    });
    await t.test('failed requests leave the current route, and mixed stacks restore their views', async () => {
      const fixture = await readFile(new URL('./test-fixtures/router.rs', import.meta.url), 'utf8');
      await writeFile(join(directory, 'src', 'lib.rs'), fixture);
      await nextBuild();
      const ui = await preview(browser, origin, band10);
      try {
        const localEntry = await ui.find('Open local');
        await ui.click(await ui.find('Fail mount'));
        await ui.waitHidden(SHIELD);
        assert(!(await ui.nodes()).some((node) => node.value === 'Uncommitted'));
        await ui.click(await ui.find('Fail system'));
        await ui.waitHidden(SHIELD);
        await ui.click(localEntry);
        await ui.find(EDGE);
        const systemEntry = await ui.find('Open system');

        await ui.click(systemEntry);
        const nestedEntry = await ui.find('Open nested');
        await ui.click(nestedEntry);
        await ui.find(EDGE);
        await ui.click(await ui.find('Back from nested'));
        await ui.waitHidden(SHIELD);
        assert.equal((await ui.find('Open nested')).id, nestedEntry.id);
        await ui.click(await ui.find('Back from system'));
        assert.equal((await ui.find('Open system')).id, systemEntry.id);
        await ui.click(await ui.find('Back from local'));
        await ui.waitHidden(SHIELD);
        assert.equal((await ui.find('Open local')).id, localEntry.id);

        await ui.click(await ui.find('Destroy during push'));
        const remounted = await ui.find('Remounted');
        await delay(400);
        assert.equal((await ui.find('Remounted')).id, remounted.id);
        assert(!(await ui.nodes()).some((node) => node.value === 'Open system'));
      } finally {
        await ui.page.close();
      }
    });
  } finally {
    await browser?.close();
    if (server && server.exitCode === null) server.kill('SIGTERM');
    await exited;
    await rm(directory, { force: true, recursive: true });
  }
});
