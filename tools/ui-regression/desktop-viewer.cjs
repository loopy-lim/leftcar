const assert = require("node:assert/strict");
const { mkdir } = require("node:fs/promises");
const path = require("node:path");
const { chromium } = require("playwright-core");

const fixture = process.env.UI_TEST_DIR ?? "/tmp/leftcar-task4-ui";
const out = path.join(fixture, "desktop-viewer-captures");
const dist = path.join(fixture, "desktop-host");
const computer = { name: "Studio editing workstation", host: "studio.local", port: 7777 };
const display = { sourceId: "panel", index: 0, name: "HEADLESS-1", width: 1920, height: 1080 };
function mock({ computer, display }) {
  const url = new URL(location.href);
  const scenario = url.searchParams.get("mock");
  const stream = url.searchParams.get("window") === "stream";
  let registered;
  let ports = [5001, 5016];
  let readFailure = false;
  let index = 0;
  const callbacks = new Map();
  window.viewerTest = {
    calls: [],
    event: (message) => callbacks.get(registered)({ message, index: index++ }),
    changePortsElsewhere: (next) => { ports = next; },
    failPortRead: () => { readFailure = true; },
  };
  window.__TAURI_INTERNALS__ = {
    transformCallback: (callback) => {
      const id = callbacks.size + 1;
      callbacks.set(id, callback);
      return id;
    },
    unregisterCallback: (id) => callbacks.delete(id),
    invoke: async (cmd, args) => {
      window.viewerTest.calls.push([cmd, args]);
      switch (cmd) {
        case "viewer_subscribe": {
          const channel = /^__CHANNEL__:(\d+)$/.exec(args.onEvent.toJSON());
          if (!channel) throw Error("Expected a Tauri channel");
          registered = Number(channel[1]);
          return null;
        }
        case "viewer_frame": {
          if (!window.viewerTest.retried) {
            window.viewerTest.retried = true;
            throw Error("temporary IPC failure");
          }
          if (window.viewerTest.sent) return new ArrayBuffer(0);
          window.viewerTest.sent = true;
          const packet = new ArrayBuffer(8 + 4 * 2 * 4);
          new Uint32Array(packet, 0, 2).set([4, 2]);
          new Uint8Array(packet, 8).fill(255);
          return packet;
        }
        case "viewer_window_state":
          return {
            canvas: scenario === "canvas",
            computer: stream ? { ...computer, host: "192.168.1.42" } : null,
            display: stream ? display : null,
            dock: "bottom",
            collapsed: false,
            diagnostics: false,
            maxFps: 60,
            scaleMode: "fit",
            fullscreen: false,
            alwaysOnTop: false,
            stream: stream ? { state: "connecting" } : null,
          };
        case "viewer_udp_ports":
          if (readFailure) {
            readFailure = false;
            throw Error("settings unavailable");
          }
          return ports;
        case "viewer_set_udp_ports":
          ports = args.udpPorts;
          return ports;
        case "viewer_computers":
          return {
            computers:
              scenario === "list"
                ? [computer, { name: "회의실 Mac", host: "meeting.local", port: 7777 }]
                : [],
          };
        case "unikit_contract_hash": return args.expectedHash;
        case "unikit_dispatch": return args.command === "normalizePairingCode" ? { digits: args.args.code } : { nearby: true };
        case "viewer_discover":
          return { discovered: [computer] };
        case "viewer_pair":
          return { state: "pending" };
        case "viewer_catalog":
          return { displays: [display, { ...display, sourceId: "d1", index: 1, name: "Studio Display" }] };
        default:
          return null;
      }
    },
  };
}

(async () => {
  await mkdir(out, { recursive: true });
  const browser = await chromium.launch({
    headless: true,
    ...(process.env.CHROMIUM_PATH && { executablePath: process.env.CHROMIUM_PATH }),
  });
  const failures = [];
  async function open(width, height, type, scenario, lang = "ko") {
    const page = await browser.newPage({ viewport: { width, height }, colorScheme: "dark" });
    page.setDefaultTimeout(5000);
    page.on("pageerror", (e) => failures.push(String(e)));
    await page.route("https://leftcar.test/**", (route) => {
      const name = new URL(route.request().url()).pathname.slice(1);
      return /^[a-zA-Z0-9_./-]+$/.test(name) && !name.includes("..")
        ? route.fulfill({ path: path.join(dist, name) })
        : route.abort();
    });
    await page.addInitScript(mock, { computer, display });
    await page.goto(`https://leftcar.test/viewer.html?window=${type}&lang=${lang}&mock=${scenario}`);
    return page;
  }
  const emit = (page, event) => page.evaluate((e) => window.viewerTest.event(e), event);
  const shot = async (page, name, strip = false) => {
    const { width } = page.viewportSize();
    const file = path.join(out, `${width}-${name}.png`);
    if (strip) {
      const el = page.locator(".v-strip");
      const bar = page.locator(".v-bar");
      if (await bar.count())
        assert.ok(
          await bar.evaluate((node) => node.scrollWidth <= node.clientWidth),
          `actions overflow: ${name}/${width}`,
        );
      const box = await el.boundingBox();
      if (name === "release-failed") assert.ok(box.height > 30);
      else if (!name.includes("diagnostics")) assert.equal(box.height, name.includes("collapsed") ? 12 : 30);
      await page.waitForFunction(
        (h) => window.viewerTest.calls.some(([cmd, args]) => cmd === "viewer_set_bar" && args.height === h),
        box.height,
      );
      await el.screenshot({ path: file });
    } else await page.screenshot({ path: file });
    console.log(file);
  };
  try {
    const surface = await open(800, 540, "stream", "canvas");
    await surface.waitForFunction(() => window.viewerTest.calls.some(([cmd]) => cmd === "viewer_window_state"));
    await emit(surface, { kind: "stream", state: "viewOnly" });
    await surface.waitForFunction(() => window.viewerTest.calls.some(([cmd, args]) => cmd === "viewer_frame" && args.paintedUs != null));
    const canvas = surface.locator(".v-surface canvas");
    assert.deepEqual(await canvas.evaluate(el => [...el.getContext("2d").getImageData(0, 0, 1, 1).data]), [255, 255, 255, 255]);
    await canvas.click();
    assert.equal(await surface.evaluate(() => window.viewerTest.calls.some(([cmd]) => cmd === "viewer_pointer")), false);
    await emit(surface, { kind: "stream", state: "controlling" });
    await canvas.click();
    const click = await surface.evaluate(() => window.viewerTest.calls.find(([cmd, args]) => cmd === "viewer_pointer" && args.button?.[1])?.[1]);
    assert.deepEqual(click.button, [1, true]);
    assert.ok(click.position.every(value => Math.abs(value - 0.5) < 0.01));
    await emit(surface, { kind: "stream", state: "ended", reason: "HostForced" });
    await canvas.waitFor({ state: "detached" });
    await surface.close();
    for (const width of [480, 1280]) {
      const page = await open(width, width === 480 ? 320 : 540, "stream", "flow");
      const send = (state) => emit(page, { kind: "stream", state });
      await page.getByText("첫 화면을 기다리는 중…").waitFor();
      await shot(page, "connecting");
      await emit(page, { kind: "stream", state: "failed", reason: "unauthorized", recovery: "Reconnect" });
      await page.getByText("화면을 열 수 없습니다").waitFor();
      await shot(page, "failed");
      assert.equal(await page.locator('.v-firewall').count(), 0);
      await emit(page, { kind: "stream", state: "failed", reason: "UDP reachability proof failed", udpPorts: [6120, 6127] });
      await page.getByText("방화벽 허용 안내", { exact: true }).click();
      const rule = page.getByText("ufw allow in proto udp from 192.168.1.42 to any port 6120:6127", { exact: true });
      await rule.scrollIntoViewIfNeeded();
      assert.ok((await rule.boundingBox()).y >= 0);
      await shot(page, "firewall-guide");
      await send("viewOnly");
      await page.getByRole("button", { name: /제어 요청/ }).waitFor();
      await shot(page, "viewOnly", true);
      await send("pendingControl");
      await page.getByRole("status").waitFor();
      await shot(page, "pendingControl", true);
      await emit(page, { kind: "settings", lang: "en", view: { scale: "fit", diagnostics: false } });
      await page.getByText("Awaiting control approval").waitFor();
      assert.ok((await page.title()).includes("Leftcar Viewer"));
      await shot(page, "pendingControl-en", true);
      await emit(page, { kind: "settings", lang: "ko" });
      await send("controlling");
      await page.getByRole("button", { name: /제어 끄기/ }).waitFor();
      await page.keyboard.press("a");
      assert.equal(
        await page.evaluate(() => window.viewerTest.calls.some(([cmd]) => cmd === "viewer_input")),
        false,
      );
      await emit(page, { kind: "capture", active: false, click: true });
      assert.ok(await page.evaluate(() => window.viewerTest.calls.some(([cmd, args]) => cmd === "viewer_set_capture" && args.active)));
      await emit(page, { kind: "capture", active: true });
      await page.keyboard.press("a");
      await page.keyboard.press("Escape");
      assert.equal(
        await page.evaluate(
          () =>
            window.viewerTest.calls.filter(
              ([cmd, args]) => cmd === "viewer_input" && args.keys?.[0]?.code === "KeyA",
            ).length,
        ),
        2,
      );
      assert.ok(
        await page.evaluate(() =>
          window.viewerTest.calls.some(([cmd, args]) => cmd === "viewer_input" && args.releaseAll),
        ),
      );
      await shot(page, "controlling", true);
      await page.getByRole("button", { name: /제어 끄기/ }).click();
      await emit(page, { kind: "control", action: "release", state: "failed", message: "command.not_found" });
      await page.getByText("제어 끄기 실패: command.not_found").waitFor();
      assert.ok(await page.getByRole("button", { name: /제어 끄기/ }).isEnabled());
      await shot(page, "release-failed", true);
      await send("viewOnly");
      await emit(page, {
        kind: "stats",
        fps: 59.8,
        rttMs: 11,
        aus: 3125,
        gaps: 2,
        inputDrops: 3,
        uploadMs: 0.4,
        decodeMs: 1.2,
        decoder: "NVDEC → OpenH264",
        width: 1920,
        height: 1080,
        streamFps: 60,
      });
      await page.getByRole("button", { name: /진단/ }).click();
      await shot(page, "diagnostics", true);
      await page.getByRole("button", { name: "접기", exact: true }).click();
      await shot(page, "collapsed-bottom", true);
      await page.getByRole("button", { name: /도구 열기/ }).click();
      await page.getByRole("button", { name: /바를 위로/ }).click();
      await page.getByRole("button", { name: "접기", exact: true }).click();
      await shot(page, "collapsed-top", true);
      await emit(page, { kind: "settings", lang: "en" });
      await emit(page, { kind: "stream", state: "ended", reason: "HostForced" });
      await page.getByText("Sharing ended").waitFor();
      await shot(page, "ended");
      await page.close();
    }
    for (const width of [420, 920]) {
      const height = width === 420 ? 600 : 610;
      const page = await open(width, height, "hub", "empty");
      const add = page.getByRole("button", { name: /컴퓨터 추가/ });
      await add.waitFor();
      await shot(page, "first-run");
      assert.equal(await page.evaluate(() => window.viewerTest.calls.some(([cmd]) => cmd === "viewer_udp_ports")), false);
      const settings = page.getByRole("button", { name: "뷰어 수신 UDP 포트", exact: true });
      await settings.click();
      const first = page.getByLabel("시작 포트", { exact: true });
      await first.fill("6010");
      await page.getByLabel("끝 포트", { exact: true }).fill("6020");
      await page.getByRole("button", { name: "범위 저장", exact: true }).click();
      await page.getByText(/현재 설정: 6010–6020/).waitFor();
      await shot(page, "viewer-port-settings");
      await page.evaluate(() => {
        window.viewerTest.failPortRead();
        window.dispatchEvent(new Event('focus'));
      });
      await page.getByRole('alert').filter({ hasText: 'settings unavailable' }).waitFor();
      await page.evaluate(() => {
        window.viewerTest.changePortsElsewhere([6500, 6500]);
        window.dispatchEvent(new Event('focus'));
      });
      await page.getByText(/현재 설정: 6500\./).waitFor();
      assert.equal(await first.inputValue(), '6500');
      await settings.click();
      await add.focus();
      await page.keyboard.press("Enter");
      await page.getByRole("button", { name: /주소로 연결/ }).click();
      await shot(page, "add");
      await page.getByLabel("컴퓨터 주소").fill("studio.local");
      await page.getByLabel("컴퓨터 화면의 6자리 연결 코드").fill("123456");
      await page.locator("form button").click();
      await page.getByText("컴퓨터에서 연결 요청을 승인해 주세요.").waitFor();
      await shot(page, "approval");
      await emit(page, { kind: "pair", state: "failed", message: "errPairingCodeInvalid" });
      await page.getByRole("alert").waitFor();
      await shot(page, "wrong-code");
      const retry = await page.locator("form button").boundingBox();
      assert.ok(retry.y + retry.height <= height, "retry clipped after wrong code");
      assert.equal(await page.getByLabel("컴퓨터 주소").inputValue(), "studio.local");
      await page.close();
      const list = await open(width, height, "hub", "list");
      await list.getByText(computer.name).waitFor();
      await shot(list, "list");
      const computerRow = list.getByRole("listitem").filter({ hasText: computer.name });
      await computerRow.getByRole("button", { name: new RegExp(`연결: ${computer.name}`) }).press("Space");
      await list.getByRole("listitem").filter({ hasText: display.name }).waitFor();
      const context = await list.getByText(computer.name, { exact: true }).boundingBox();
      const back = await list.locator(".v-back").boundingBox();
      assert.ok(context.y >= back.y + back.height, "computer name must not run into the back control");
      await shot(list, "displays");
      await list.getByRole("button", { name: /모두 열기/ }).click();
      assert.equal(
        await list.evaluate(
          () => window.viewerTest.calls.filter(([cmd]) => cmd === "viewer_open_display").length,
        ),
        2,
      );
      await list.close();
    }
    assert.deepEqual(failures, []);
  } finally {
    await browser.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
