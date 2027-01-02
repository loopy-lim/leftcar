const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const { mkdir } = require("node:fs/promises");
const path = require("node:path");

const fixture = process.env.UI_TEST_DIR ?? "/tmp/leftcar-task4-ui";
const out = path.join(fixture, "unikit-host-captures");
const pageUrl = (query) => `file://${fixture}/unikit-host.html?${query}`;
const PRIMARY = "rgb(86, 90, 201)";
const WAITING = "원격 화면의 첫 프레임을 기다리는 중…";

(async () => {
  const browser = await chromium.launch({ headless: true });
  let failures = 0;
  await mkdir(out, { recursive: true });
  const run = async (name, query, test, { width = 1120, height = 760 } = {}) => {
    const page = await browser.newPage({ viewport: { width, height } });
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    try {
      await page.goto(pageUrl(query));
      await test(page);
      assert.deepEqual(errors, [], "page errors");
      console.log(`PASS actual UniKitDesktopApp ${name}`);
    } catch (error) {
      failures += 1;
      await page.screenshot({ path: path.join(out, `${name.replace(/\W+/g, "-")}.png`) }).catch(() => undefined);
      console.error(`FAIL ${name}: ${error.stack}`);
    } finally {
      await page.close();
    }
  };
  const calls = (page, name) =>
    page.evaluate((method) => window.unikitIo.calls.filter((call) => call[0] === method), name);
  const openStream = async (page) => {
    await page.getByRole("tab", { name: "다른 컴퓨터에 연결", exact: true }).click();
    await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
    await page.getByRole("button", { name: "화면 열기: Studio Mac HEADLESS-1", exact: true }).click();
  };

  try {
    await run(
      "language toggle keeps the active pairing code and unmount cancels it",
      "firstRun=1",
      async (page) => {
        await page.getByRole("button", { name: "연결 코드 만들기", exact: true }).click();
        await page.getByText("482 913", { exact: true }).waitFor();
        assert.equal((await calls(page, "beginPairing")).length, 1);
        await page.getByRole("button", { name: "English", exact: true }).click();
        await page.getByText("Pair a new device", { exact: true }).waitFor();
        await page.waitForTimeout(2300);
        assert.deepEqual(await calls(page, "cancelPairing"), [], "language change must not cancel");
        assert.deepEqual(await calls(page, "setLanguage"), [["setLanguage", "en"]]);
        assert.equal((await calls(page, "beginPairing")).length, 1);
        await page.getByText("482 913", { exact: true }).waitFor();
        await page.screenshot({ path: path.join(out, "wide-en-pairing.png") });
        await page.evaluate(() => window.mountUnikit(false));
        await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "cancelPairing"));
        assert.deepEqual(await calls(page, "cancelPairing"), [["cancelPairing", "offer-1"]]);
      },
    );

    await run("first-run action replaces an expired pairing code", "lang=en&firstRun=1&expiresIn=1", async (page) => {
      await page.getByRole("button", { name: "Generate Pairing Code", exact: true }).click();
      await page.getByText("482 913", { exact: true }).waitFor();
      await page.getByText("Pairing code expired. Create a new code.", { exact: true }).waitFor();
      await page.getByRole("tab", { name: "Share my screen", exact: true }).click();
      await page.getByRole("button", { name: "Generate Pairing Code", exact: true }).click();
      await page.getByText("482 914", { exact: true }).waitFor();
      assert.equal((await calls(page, "beginPairing")).length, 2);
      assert.equal(await page.getByText("Pairing code expired. Create a new code.", { exact: true }).count(), 0);
      assert.deepEqual(await calls(page, "cancelPairing"), []);
    });

    for (const [query, open, prompt, primary] of [
      ["unauthorized=1", "화면 목록: Studio Mac", "Studio Mac의 6자리 연결 코드를 입력하세요", "연결 요청"],
      ["lang=en&unauthorized=1", "Displays: Studio Mac", "Enter the 6-digit pairing code shown on Studio Mac", "Pair"],
    ]) {
      await run(`unpaired computer keeps a single primary action (${query})`, query, async (page) => {
        await page.getByRole("tab", { name: /다른 컴퓨터에 연결|Connect to a computer/ }).click();
        await page.getByRole("button", { name: open, exact: true }).click();
        await page.getByText(prompt, { exact: true }).waitFor();
        const primaries = await page.evaluate(
          (color) =>
            [...document.querySelectorAll('[role="button"]')]
              .filter((element) => getComputedStyle(element).backgroundColor === color)
              .map((element) => element.getAttribute("aria-label") ?? element.textContent),
          PRIMARY,
        );
        assert.deepEqual(primaries, [primary]);
      });
    }

    for (const [lang, copyName, copiedName] of [
      ["ko", "주소 복사", "복사됨"],
      ["en", "Copy Address", "Copied"],
    ]) {
      await run(`wide sidebar keeps the full host address beside copy (${lang})`, `lang=${lang}`, async (page) => {
        const address = page.getByText("192.168.1.24:7777", { exact: true }).first();
        await address.waitFor();
        const clipped = await address.evaluate((element) => {
          for (let node = element, depth = 0; node && depth < 4; node = node.parentElement, depth += 1) {
            if (getComputedStyle(node).textOverflow === "ellipsis") return node.scrollWidth > node.clientWidth;
          }
          throw new Error("address text has no single-line clamp");
        });
        assert.equal(clipped, false, "address must not truncate");
        await page.getByRole("button", { name: copyName, exact: true }).click();
        await page.getByRole("button", { name: copiedName, exact: true }).waitFor();
        assert.equal(await page.evaluate(() => window.unikitIo.clipboard), "192.168.1.24:7777");
      });
    }

    await run("waiting stream overlay never takes pointer coordinates", "stream=wait", async (page) => {
      await openStream(page);
      await page.getByText(WAITING, { exact: true }).waitFor();
      await page.getByRole("button", { name: "조작 중", exact: true }).waitFor();
      const stage = page.locator('[aria-label="Studio Mac HEADLESS-1"]').locator("xpath=../..");
      const rect = await stage.evaluate((element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x, y, width, height };
      });
      await stage.evaluate((element) => {
        element.dataset.stage = "true";
      });
      const scale = Math.min(rect.width / 1920, rect.height / 1080);
      const drawn = { width: 1920 * scale, height: 1080 * scale };
      const inset = { x: (rect.width - drawn.width) / 2, y: (rect.height - drawn.height) / 2 };
      const center = {
        x: Math.round(rect.x + rect.width / 2),
        y: Math.round(rect.y + rect.height / 2),
      };
      const corner = {
        x: Math.round(rect.x + inset.x) + 2,
        y: Math.round(rect.y + inset.y) + 2,
      };
      for (const point of [center, corner]) {
        const hitStage = await page.evaluate(
          ({ x, y }) => document.elementFromPoint(x, y)?.dataset.stage === "true",
          point,
        );
        assert.equal(hitStage, true, "the stage must be the touch target over its children");
      }
      for (const point of [center, corner]) {
        await page.mouse.click(point.x, point.y);
      }
      const sent = (await calls(page, "sendViewerInput")).map(([, input]) => input);
      const remote = (point) => ({
        x: Math.round(((point.x - rect.x - inset.x) / drawn.width) * 65535),
        y: Math.round(((point.y - rect.y - inset.y) / drawn.height) * 65535),
      });
      const near = (actual, expected, label) => {
        // react-native-web rounds the responder box to whole pixels; allow that quantization.
        const tolerance = { x: 65535 / drawn.width, y: 65535 / drawn.height };
        for (const axis of ["x", "y"]) {
          assert.ok(
            Math.abs(actual[axis] - expected[axis]) <= tolerance[axis],
            `${label} ${axis}: ${actual[axis]} vs ${expected[axis]}`,
          );
        }
      };
      assert.deepEqual(sent.map((input) => [input.kind, input.button, input.down]), [
        ["button", 1, true],
        ["button", 1, false],
        ["button", 1, true],
        ["button", 1, false],
      ]);
      near(sent[0], { x: 32768, y: 32768 }, "center down");
      near(sent[1], { x: 32768, y: 32768 }, "center up");
      near(sent[2], remote(corner), "corner down");
      near(sent[3], remote(corner), "corner up");
      await page.screenshot({ path: path.join(out, "wide-stream-waiting.png") });
      await page.getByRole("button", { name: "닫기", exact: true }).click();
      await page.getByRole("tab", { name: "다른 컴퓨터에 연결", exact: true }).waitFor();
      assert.deepEqual(
        (await calls(page, "sendViewerInput")).map(([, input]) => input.kind),
        ["button", "button", "button", "button", "release_all"],
      );
      assert.equal((await calls(page, "closeViewerStream")).length, 1);
    });

    await run("stream openFailed shows one recovery notice", "stream=openFailed", async (page) => {
      await openStream(page);
      await page.getByText("원격 화면을 열 수 없습니다", { exact: true }).waitFor();
      await page.getByText("decoder unavailable", { exact: true }).waitFor();
      await page.getByText("실패", { exact: true }).waitFor();
      assert.equal(await page.getByText(WAITING, { exact: true }).count(), 0);
      assert.equal(await page.getByRole("button", { name: "다시 연결", exact: true }).count(), 1);
    });

    await run("a failed stream does not accept control requests", "stream=openFailed", async (page) => {
      await openStream(page);
      const control = page.getByRole("button", { name: "조작 요청", exact: true });
      await control.waitFor();
      assert.equal(await control.isDisabled(), true);
      await page.getByText("원격 화면을 열 수 없습니다", { exact: true }).waitFor();
      assert.equal(await control.isDisabled(), true);
      await page.waitForTimeout(700);
      assert.equal(await page.getByRole("button", { name: "조작 승인 대기 중", exact: true }).count(), 0);
      assert.deepEqual(await calls(page, "setViewerControl"), []);
    });

    for (const [scenario, title, detail, badge] of [
      ["requestFailed", "요청을 처리하지 못했습니다", "requestInputEnable rejected by host", "공유 중"],
      ["terminated", "원격 화면 연결이 중단되었습니다", "stopped", "종료됨"],
      ["endedSilently", "원격 화면을 열 수 없습니다", "원격 화면 스트림이 종료되었습니다.", "종료됨"],
      ["requestFailedEarly", "요청을 처리하지 못했습니다", "requestInputEnable rejected by host", "연결 중"],
    ]) {
      await run(`stream ${scenario} shows one recovery notice`, `stream=${scenario}`, async (page) => {
        await openStream(page);
        await page.getByText(title, { exact: true }).waitFor();
        await page.getByText(detail, { exact: true }).waitFor();
        await page.getByText(badge, { exact: true }).waitFor();
        assert.equal(await page.getByText(WAITING, { exact: true }).count(), 0);
        assert.equal(await page.getByRole("button", { name: "다시 연결", exact: true }).count(), 1);
      });
    }

    for (const [scenario, title] of [
      ["unauthorized", "원격 화면을 열 수 없습니다"],
      ["unauthorizedLate", "원격 화면 연결이 중단되었습니다"],
    ]) {
      await run(`fatal unauthorized reason reaches the viewer (${scenario})`, `stream=${scenario}`, async (page) => {
        await openStream(page);
        await page.getByText(title, { exact: true }).waitFor();
        await page.getByText("unauthorized: 다시 페어링해 주세요.", { exact: true }).waitFor();
        assert.equal(await page.getByText("원격 화면 스트림이 종료되었습니다.", { exact: true }).count(), 0);
        await page.getByRole("button", { name: "다시 연결", exact: true }).waitFor();
      });
    }

    await run("failed reconnect shows its own reason, then a clean stream", "stream=terminated", async (page) => {
      await openStream(page);
      await page.getByText("stopped", { exact: true }).waitFor();
      await page.evaluate(() => {
        window.unikitIo.reconnectOutcome = "connection refused";
      });
      await page.getByRole("button", { name: "다시 연결", exact: true }).click();
      await page.getByText("connection refused", { exact: true }).waitFor();
      await page.waitForTimeout(700);
      assert.equal(await page.getByText("stopped", { exact: true }).count(), 0);
      await page.getByText("원격 화면 연결이 중단되었습니다", { exact: true }).waitFor();
      await page.evaluate(() => {
        window.unikitIo.reconnectOutcome = "ok";
      });
      await page.getByRole("button", { name: "다시 연결", exact: true }).click();
      await page.getByText("공유 중", { exact: true }).waitFor();
      assert.equal(await page.getByText("connection refused", { exact: true }).count(), 0);
      assert.equal(await page.getByText(WAITING, { exact: true }).count(), 0);
      assert.equal(await page.getByRole("button", { name: "다시 연결", exact: true }).count(), 0);
    });

    await run("successful reconnect clears an earlier request failure", "stream=control", async (page) => {
      await openStream(page);
      await page.getByRole("button", { name: "조작 요청", exact: true }).waitFor();
      await page.evaluate(() => {
        window.unikitIo.controlThrow = "No active viewer stream";
        window.unikitIo.reconnectOutcome = "ok";
      });
      await page.getByRole("button", { name: "조작 요청", exact: true }).click();
      await page.getByText("No active viewer stream", { exact: true }).waitFor();
      await page.getByRole("button", { name: "다시 연결", exact: true }).click();
      await page.getByText("공유 중", { exact: true }).waitFor();
      await page.waitForTimeout(700);
      assert.equal(await page.getByText("No active viewer stream", { exact: true }).count(), 0);
      assert.equal(await page.getByRole("button", { name: "다시 연결", exact: true }).count(), 0);
    });

    await run("unmount during an in-flight pairing request cancels the offer", "firstRun=1", async (page) => {
      await page.getByRole("button", { name: "연결 코드 만들기", exact: true }).waitFor();
      await page.evaluate(() => {
        window.unikitIo.deferPairing = true;
      });
      await page.getByRole("button", { name: "연결 코드 만들기", exact: true }).click();
      await page.waitForFunction(() => window.unikitIo.pendingPair.length === 1);
      await page.evaluate(() => window.mountUnikit(false));
      await page.evaluate(() => window.unikitIo.resolvePairing());
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "cancelPairing"));
      assert.deepEqual(await calls(page, "cancelPairing"), [["cancelPairing", "offer-1"]]);
    });

    await run("one primary action across every saved computer", "unauthorized=1&twoComputers=1", async (page) => {
      await page.getByRole("tab", { name: "다른 컴퓨터에 연결", exact: true }).click();
      await page.getByRole("button", { name: "화면 목록: Studio Linux", exact: true }).click();
      await page.getByText("Studio Linux의 6자리 연결 코드를 입력하세요", { exact: true }).waitFor();
      const primaries = await page.evaluate(
        (color) =>
          [...document.querySelectorAll('[role="button"]')]
            .filter((element) => getComputedStyle(element).backgroundColor === color)
            .map((element) => element.getAttribute("aria-label") ?? element.textContent),
        PRIMARY,
      );
      assert.deepEqual(primaries, ["연결 요청"]);
    });

    const openHub = async (page) => {
      await page.getByRole("tab", { name: /다른 컴퓨터에 연결|Connect to a computer/ }).click();
      await page.getByRole("button", { name: /화면 목록: Studio Mac|Displays: Studio Mac/ }).waitFor();
    };
    const submitCode = async (page, computer) => {
      await page.getByLabel("6자리 연결 코드", { exact: true }).fill("123456");
      await page.getByRole("button", { name: "연결 요청", exact: true }).click();
      await page.getByRole("button", { name: "취소", exact: true }).waitFor();
    };

    for (const [query, open, first, second] of [
      ["unauthorized=1&twoComputers=1", "화면 목록", "Studio Mac의 6자리 연결 코드를 입력하세요", "Studio Linux의 6자리 연결 코드를 입력하세요"],
      ["lang=en&unauthorized=1&twoComputers=1", "Displays", "Enter the 6-digit pairing code shown on Studio Mac", "Enter the 6-digit pairing code shown on Studio Linux"],
    ]) {
      await run(`opening a second catalog replaces the first (${query})`, query, async (page) => {
        await openHub(page);
        await page.getByRole("button", { name: `${open}: Studio Mac`, exact: true }).click();
        await page.getByText(first, { exact: true }).waitFor();
        await page.getByRole("button", { name: `${open}: Studio Linux`, exact: true }).click();
        await page.getByText(second, { exact: true }).waitFor();
        assert.equal(await page.getByText(first, { exact: true }).count(), 0);
        const primaries = await page.evaluate(
          (color) =>
            [...document.querySelectorAll('[role="button"]')]
              .filter((element) => getComputedStyle(element).backgroundColor === color)
              .map((element) => element.getAttribute("aria-label") ?? element.textContent),
          PRIMARY,
        );
        assert.deepEqual(primaries, [query.startsWith("lang=en") ? "Pair" : "연결 요청"]);
      });
    }

    await run("a newer pairing supersedes the pending one without pairing the older computer", "unauthorized=1&twoComputers=1", async (page) => {
      await openHub(page);
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await submitCode(page, "Studio Mac");
      await page.waitForFunction(() => window.unikitIo.calls.filter((call) => call[0] === "viewerPairState").length >= 2);
      await page.getByRole("button", { name: "화면 목록: Studio Linux", exact: true }).click();
      await submitCode(page, "Studio Linux");
      await page.evaluate(() => window.unikitIo.resolvePair("paired"));
      await page.waitForFunction(
        (count) => window.unikitIo.calls.filter((call) => call[0] === "loadViewerCatalog").length > count,
        2,
      );
      await page.waitForTimeout(900);
      const catalogs = (await calls(page, "loadViewerCatalog")).map(([, host]) => host);
      assert.deepEqual(catalogs, ["127.0.0.1", "127.0.0.2", "127.0.0.2"]);
      assert.deepEqual((await calls(page, "pairViewerComputer")).map(([, host]) => host), ["127.0.0.1", "127.0.0.2"]);
    });

    await run("forgetting a computer drops its catalog, probe, error, and frees the primary action", "unauthorized=1&twoComputers=1", async (page) => {
      await openHub(page);
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await page.getByText("Studio Mac의 6자리 연결 코드를 입력하세요", { exact: true }).waitFor();
      await page.getByRole("button", { name: "연결 확인: Studio Mac", exact: true }).click();
      await page.getByText("응답함 · 4ms", { exact: true }).waitFor();
      await page.getByLabel("6자리 연결 코드", { exact: true }).fill("12");
      await page.getByRole("button", { name: "연결 요청", exact: true }).click();
      await page.getByText("6자리 숫자 코드를 입력하세요.", { exact: true }).waitFor();
      await page.getByRole("button", { name: "삭제: Studio Mac", exact: true }).click();
      await page.getByText("Studio Mac", { exact: true }).waitFor({ state: "detached" });
      assert.equal(await page.getByText("6자리 연결 코드", { exact: true }).count(), 0);
      const primaries = await page.evaluate(
        (color) =>
          [...document.querySelectorAll('[role="button"]')]
            .filter((element) => getComputedStyle(element).backgroundColor === color)
            .map((element) => element.getAttribute("aria-label") ?? element.textContent),
        PRIMARY,
      );
      assert.deepEqual(primaries, ["화면 목록: Studio Linux"]);
      await page.getByLabel("컴퓨터 이름", { exact: true }).fill("Studio Mac");
      await page.getByLabel("컴퓨터 주소", { exact: true }).fill("127.0.0.1");
      await page.getByRole("button", { name: "컴퓨터 추가", exact: true }).click();
      await page.getByText("Studio Mac", { exact: true }).waitFor();
      assert.equal(await page.getByText("응답함 · 4ms", { exact: true }).count(), 0);
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await page.getByText("Studio Mac의 6자리 연결 코드를 입력하세요", { exact: true }).waitFor();
      assert.equal(await page.getByText("6자리 숫자 코드를 입력하세요.", { exact: true }).count(), 0);
    });

    await run("forgetting a computer ignores its late catalog reply", "unauthorized=1&twoComputers=1", async (page) => {
      await openHub(page);
      await page.evaluate(() => {
        window.unikitIo.deferCatalog = true;
      });
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await page.getByRole("button", { name: "삭제: Studio Mac", exact: true }).click();
      await page.getByText("Studio Mac", { exact: true }).waitFor({ state: "detached" });
      await page.evaluate(() => window.unikitIo.pendingCatalogs.forEach((resolve) => resolve()));
      await page.waitForTimeout(300);
      assert.equal(await page.getByText("Studio Mac의 6자리 연결 코드를 입력하세요", { exact: true }).count(), 0);
      const primaries = await page.evaluate(
        (color) =>
          [...document.querySelectorAll('[role="button"]')]
            .filter((element) => getComputedStyle(element).backgroundColor === color)
            .map((element) => element.getAttribute("aria-label") ?? element.textContent),
        PRIMARY,
      );
      assert.deepEqual(primaries, ["화면 목록: Studio Linux"]);
    });

    await run("forgetting a computer cancels its pending pairing attempt", "unauthorized=1&twoComputers=1", async (page) => {
      await openHub(page);
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await submitCode(page, "Studio Mac");
      await page.waitForFunction(() => window.unikitIo.calls.filter((call) => call[0] === "viewerPairState").length >= 2);
      await page.getByRole("button", { name: "삭제: Studio Mac", exact: true }).click();
      await page.getByText("Studio Mac", { exact: true }).waitFor({ state: "detached" });
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "cancelViewerPair"));
      await page.evaluate(() => window.unikitIo.resolvePair("paired"));
      await page.waitForTimeout(900);
      assert.equal((await calls(page, "cancelViewerPair")).length, 1);
      assert.equal((await calls(page, "loadViewerCatalog")).length, 1);
      assert.equal(await page.getByText("Studio Mac의 6자리 연결 코드를 입력하세요", { exact: true }).count(), 0);
    });

    await run("unmount stops pairing polls", "unauthorized=1", async (page) => {
      await openHub(page);
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await submitCode(page, "Studio Mac");
      await page.waitForFunction(() => window.unikitIo.calls.filter((call) => call[0] === "viewerPairState").length >= 2);
      await page.evaluate(() => window.mountUnikit(false));
      const atUnmount = (await calls(page, "viewerPairState")).length;
      await page.waitForTimeout(1300);
      const after = (await calls(page, "viewerPairState")).length;
      assert.ok(after <= atUnmount + 1, `polls after unmount: ${after - atUnmount}`);
    });

    await run("multi-display catalog keeps one filled open action", "twoDisplays=1", async (page) => {
      await page.getByRole("tab", { name: "다른 컴퓨터에 연결", exact: true }).click();
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await page.getByRole("button", { name: "화면 열기: Studio Mac HEADLESS-2", exact: true }).waitFor();
      const primaries = await page.evaluate(
        (color) =>
          [...document.querySelectorAll('[role="button"]')]
            .filter((element) => getComputedStyle(element).backgroundColor === color)
            .map((element) => element.getAttribute("aria-label") ?? element.textContent),
        PRIMARY,
      );
      assert.deepEqual(primaries, ["화면 열기: Studio Mac HEADLESS-1"]);
    });


    await run("multi-display catalogs keep one filled open action after switching computers", "twoDisplays=1&twoComputers=1", async (page) => {
      const primaries = async () =>
        page.evaluate(
          (color) =>
            [...document.querySelectorAll('[role="button"]')]
              .filter((element) => getComputedStyle(element).backgroundColor === color)
              .map((element) => element.getAttribute("aria-label") ?? element.textContent),
          PRIMARY,
        );
      await openHub(page);
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await page.getByRole("button", { name: "화면 열기: Studio Mac HEADLESS-2", exact: true }).waitFor();
      assert.deepEqual(await primaries(), ["화면 열기: Studio Mac HEADLESS-1"]);
      await page.getByRole("button", { name: "화면 목록: Studio Linux", exact: true }).click();
      await page.getByRole("button", { name: "화면 열기: Studio Linux HEADLESS-2", exact: true }).waitFor();
      assert.equal(await page.getByRole("button", { name: "화면 열기: Studio Mac HEADLESS-2", exact: true }).count(), 0);
      assert.deepEqual(await primaries(), ["화면 열기: Studio Linux HEADLESS-1"]);
    });
    await run(
      "offline notice shows why the host service is unreachable",
      "offline=1&offlineDetail=leftcar-hostd%20exited%3A%20Wayland%20connect%20failed",
      async (page) => {
        const notice = page.getByRole("alert").filter({ hasText: "Wayland connect failed" });
        await notice.waitFor();
        assert.match(await notice.textContent(), /호스트 서비스\(leftcar-hostd\)를 실행한 뒤 다시 시도하세요/);
        await page.getByRole("button", { name: "다시 시도", exact: true }).waitFor();
      },
    );

    const lastTray = async (page) => (await calls(page, "updateTray")).at(-1)?.[1];
    const pushTray = (page, action) =>
      page.evaluate((next) => {
        window.unikitIo.trayActions.push(next);
      }, action);

    await run("tray mirrors sharing, approval, and offline states in the current language", "pending=1", async (page) => {
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "updateTray" && call[1].sharing));
      let tray = await lastTray(page);
      assert.equal(tray.detail, "공유 중 · 화면 1개");
      assert.deepEqual(
        [tray.showLabel, tray.pairingLabel, tray.stopLabel, tray.quitLabel],
        ["화면 공유 관리", "연결 코드 만들기…", "모든 공유 중지", "Leftcar Host 종료"],
      );
      await pushTray(page, "stop_sharing");
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "forceStopSession"));
      await page.waitForFunction(
        () => window.unikitIo.calls.some((call) => call[0] === "updateTray" && !call[1].sharing),
      );
      tray = await lastTray(page);
      assert.deepEqual((await calls(page, "forceStopSession")).map(([, session]) => session), [7]);
      assert.equal(tray.detail, "연결 요청 1건 승인 대기");
      assert.equal(await page.getByText("1개 화면 공유 중", { exact: true }).count(), 0);
      assert.equal((await calls(page, "showWindow")).length, 0);
      await page.getByRole("button", { name: "English", exact: true }).click();
      await page.waitForFunction(() =>
        window.unikitIo.calls.some((call) => call[0] === "updateTray" && call[1].quitLabel === "Quit Leftcar Host"),
      );
      tray = await lastTray(page);
      assert.deepEqual(
        [tray.detail, tray.showLabel, tray.pairingLabel, tray.stopLabel],
        ["Awaiting approval for 1 request", "Manage screen sharing", "Generate Pairing Code…", "Stop all sharing"],
      );
    });

    await run("idle and offline hosts describe themselves in the tray", "firstRun=1", async (page) => {
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "updateTray" && call[1].detail === "백그라운드 실행 중"));
      await page.goto(pageUrl("offline=1"));
      await page.waitForFunction(() =>
        window.unikitIo.calls.some((call) => call[0] === "updateTray" && call[1].detail === "호스트 서비스 오프라인"),
      );
    });

    await run("tray pairing action shows the window and starts a pairing code", "firstRun=1", async (page) => {
      await page.getByRole("button", { name: "연결 코드 만들기", exact: true }).waitFor();
      await pushTray(page, "pairing");
      await page.getByText("482 913", { exact: true }).waitFor();
      assert.equal((await calls(page, "showWindow")).length, 1);
      assert.deepEqual((await calls(page, "beginPairing")).length, 1);
    });


    await run("tray show and pairing leave an open viewer stream for their tabs", "stream=live", async (page) => {
      await openStream(page);
      await page.getByRole("button", { name: "조작 요청", exact: true }).waitFor();
      await pushTray(page, "show");
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "closeViewerStream"));
      await page.getByText("1개 화면 공유 중", { exact: true }).waitFor();
      assert.equal(await page.getByRole("button", { name: "조작 요청", exact: true }).count(), 0);
      await openStream(page);
      await pushTray(page, "pairing");
      await page.getByText("482 913", { exact: true }).waitFor();
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "beginPairing"));
      assert.equal((await calls(page, "showWindow")).length, 2);
      assert.equal((await calls(page, "closeViewerStream")).length, 2);
    });

    await run("tray stop waits for the stop to finish before refreshing", "", async (page) => {
      await page.getByText("1개 화면 공유 중", { exact: true }).waitFor();
      await page.evaluate(() => {
        window.unikitIo.deferStop = true;
      });
      const before = (await calls(page, "updateTray")).length;
      await pushTray(page, "stop_sharing");
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "forceStopSession"));
      await page.waitForTimeout(300);
      const during = (await calls(page, "updateTray")).slice(before);
      assert.equal(during.some((call) => call[1].sharing === false), false);
      await page.evaluate(() => window.unikitIo.pendingStops.forEach((resolve) => resolve()));
      await page.waitForFunction(() =>
        window.unikitIo.calls.some((call) => call[0] === "updateTray" && !call[1].sharing),
      );
      assert.equal(await page.getByText("1개 화면 공유 중", { exact: true }).count(), 0);
    });

    await run("tray navigation discards a stream that finishes opening late", "stream=live", async (page) => {
      await page.getByRole("tab", { name: "다른 컴퓨터에 연결", exact: true }).click();
      await page.getByRole("button", { name: "화면 목록: Studio Mac", exact: true }).click();
      await page.evaluate(() => {
        window.unikitIo.deferOpenStream = true;
      });
      await page.getByRole("button", { name: "화면 열기: Studio Mac HEADLESS-1", exact: true }).click();
      await page.waitForFunction(() => window.unikitIo.pendingOpens.length === 1);
      await pushTray(page, "show");
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "showWindow"));
      await page.evaluate(() => window.unikitIo.pendingOpens.forEach((resolve) => resolve()));
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "closeViewerStream"));
      await page.getByText("1개 화면 공유 중", { exact: true }).waitFor();
      assert.equal(await page.getByRole("button", { name: "조작 요청", exact: true }).count(), 0);
    });
    await run("tray activation shows the window and quit exits", "", async (page) => {
      await page.getByText("1개 화면 공유 중", { exact: true }).waitFor();
      await pushTray(page, "activate");
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "showWindow"));
      await pushTray(page, "quit");
      await page.waitForFunction(() => window.unikitIo.calls.some((call) => call[0] === "quit"));
    });

    await run("control request shows the approval wait until the computer grants it", "stream=control", async (page) => {
      await openStream(page);
      await page.getByRole("button", { name: "조작 요청", exact: true }).click();
      await page.getByRole("button", { name: "조작 승인 대기 중", exact: true }).waitFor();
      assert.equal(await page.getByRole("button", { name: "조작 승인 대기 중", exact: true }).isDisabled(), true);
      await page.evaluate(() => window.unikitIo.grantControl());
      await page.getByRole("button", { name: "조작 중", exact: true }).waitFor();
      assert.deepEqual(await calls(page, "setViewerControl"), [["setViewerControl", true]]);
      await page.getByRole("button", { name: "키보드 · 스크롤", exact: true }).click();
      await page.getByRole("button", { name: "전송", exact: true }).waitFor();
      const primaries = await page.evaluate(
        (color) =>
          [...document.querySelectorAll('[role="button"]')]
            .filter((element) => getComputedStyle(element).backgroundColor === color)
            .map((element) => element.getAttribute("aria-label") ?? element.textContent),
        PRIMARY,
      );
      assert.deepEqual(primaries, ["조작 중"]);
    });

    await run("rejected control request returns to the request action with the reason", "stream=controlRejected", async (page) => {
      await openStream(page);
      await page.getByRole("button", { name: "조작 요청", exact: true }).click();
      await page.getByText("요청을 처리하지 못했습니다", { exact: true }).waitFor();
      await page.getByText("requestInputEnable rejected by host", { exact: true }).waitFor();
      await page.getByRole("button", { name: "조작 요청", exact: true }).waitFor();
      assert.equal(await page.getByRole("button", { name: "조작 승인 대기 중", exact: true }).count(), 0);
      assert.deepEqual(await calls(page, "setViewerControl"), [["setViewerControl", true]]);
    });
  } finally {
    await browser.close();
  }
  if (failures) process.exitCode = 1;
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
