const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs");
const output = fs.mkdtempSync(
  path.join(require("node:os").tmpdir(), "leanhop-browser-"),
);
console.log("Screenshots", output);
const { pathToFileURL } = require("node:url");
(async () => {
  const b = await chromium.launch({
    executablePath:
      process.env.CHROME_PATH ||
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    headless: true,
  });
  try {
    for (const width of [1440, 1024, 390, 320]) {
      const p = await b.newPage({ viewport: { width, height: 1050 } });
      const errors = [];
      p.on("pageerror", (e) => errors.push(String(e)));
      p.on("request", (req) => {
        if (!req.url().startsWith("file:")) errors.push(req.url());
      });
      await p.goto(pathToFileURL(path.resolve(process.argv[2])).href);
      p.setDefaultTimeout(2500);
      console.log(
        width,
        await p.locator("h1").first().textContent(),
        await p.evaluate(() => document.documentElement.scrollWidth),
        errors,
      );
      await p.screenshot({
        path: path.join(output, "overview" + width + ".png"),
      });
      assert.equal(
        await p.evaluate(() => document.documentElement.scrollWidth),
        width,
      );
      if (width <= 570) {
        assert((await p.locator("aside").boundingBox()).height < 150);
      }
      assert.equal(await p.locator(".column").count(), 12);
      assert((await p.locator(".readout").textContent()).includes("60%"));
      await p.getByRole("button", { name: /Compare prompts/ }).click();
      const impact = p.locator(".impact");
      assert.match(await impact.textContent(), /14.6% fewer tokens/);
      assert.match(await impact.textContent(), /600 more/);
      assert.match(await impact.textContent(), /Fewer assisted runs passed/);
      assert.match(
        await impact.textContent(),
        /Missing or failing final checks/,
      );
      assert.equal(
        await p.evaluate(() => document.documentElement.scrollWidth),
        width,
      );
      await p.screenshot({
        path: path.join(output, "impact" + width + ".png"),
      });
      await p.selectOption("#category", "Data export");
      assert.match(await impact.textContent(), /11.9% fewer tokens/);
      await p.selectOption("#category", "");
      await p.locator('nav [data-page="Overview"]').click();
      assert.equal(await p.locator(".distanceRow").count(), 3);
      const ledger = p.getByRole("table", { name: "Case conclusion" });
      assert.match(await ledger.innerText(), /Correction turns/);
      assert.match(await ledger.innerText(), /6,000 tokens/);
      await p.locator(".caseSummary summary").click();
      assert.equal(await p.locator(".caseSummary details tbody tr").count(), 3);
      assert.equal(await p.evaluate(() => document.documentElement.scrollWidth),width);
      await p.locator(".caseSummary summary").click();
      await p.locator(".distanceRow").first().click();
      assert.match(await p.locator(".readout").textContent(), /57.1%/);
      await p.locator('[data-turn="2"].stop').click();
      assert(
        (await p.locator(".readout").textContent()).includes(
          "revised requirement",
        ),
      );
      await p.getByRole("button", { name: "Previous turn" }).click();
      assert((await p.locator(".readout").textContent()).includes("5,000 in"));
      await p.locator(".brief summary").click();
      assert(
        (await p.locator(".brief p").textContent()).includes("comma_in_name"),
      );
      await p.locator("#copy-plan").click();
      await p.waitForFunction(
        () =>
          document.querySelector("#feedback textarea") ||
          document
            .querySelector("#feedback")
            .textContent.startsWith("Prompt copied"),
      );
      await p.locator(".source").click();
      await p.locator("#view-path").click();
      assert.equal(await p.locator("#title").textContent(), "Task trajectory");
      await p.selectOption("#path-task", { index: 0 });
      assert.equal(await p.locator("#path-task").inputValue(), "0");
      await p.locator('nav [data-page="Overview"]').click();
      await p.locator('button[data-metric="Hops"]').click();
      await p.locator(".column").first().scrollIntoViewIfNeeded();
      await p.locator(".column").first().hover();
      assert(await p.locator("#tip").isVisible());
      await p.locator('[data-page="Tasks"]').first().click();
      await p.locator("#query").fill("orders");
      assert.equal(await p.locator("tbody tr").count(), 1);
      await p.locator("button.name").first().click();
      assert((await p.locator("dialog").textContent()).includes("10,000"));
      assert((await p.locator("dialog").textContent()).includes("57.1%"));
      await p.screenshot({
        path: path.join(output, "drawer" + width + ".png"),
      });
      await p.keyboard.press("Escape");
      for (const name of ["Usage", "Compare", "Insights", "Overview"]) {
        await p.locator('nav [data-page="' + name + '"]').click();
        assert.equal(
          await p.evaluate(() => document.documentElement.scrollWidth),
          width,
        );
        if (name === "Compare")
          assert(
            await p
              .locator("body")
              .textContent()
              .then((s) => s.includes("Median workflow tokens")),
          );
      }
      await p.selectOption("#category", "Bug fix");
      await p.selectOption("#agent", "Codex");
      await p.selectOption("#period", "7 days");
      const [download] = await Promise.all([
        p.waitForEvent("download"),
        p.locator("#export").click(),
      ]);
      assert.equal(download.suggestedFilename(), "leanhop-tasks.csv");
      assert.deepEqual(errors, []);
      assert(
        (await fs.promises.readFile(await download.path(), "utf8")).startsWith(
          '"Task","Category"',
        ),
      );
      if (process.argv[3]) {
        await p.goto(pathToFileURL(path.resolve(process.argv[3])).href);
        await p.locator('nav [data-page="Trajectory"]').click();
        const option = p.locator("#path-task option").filter({
          hasText: "psf__requests-1142 · gpt-5.2-2025-12-11",
        });
        await p.selectOption("#path-task", await option.getAttribute("value"));
        const panel = p.locator(".requests");
        assert.match(await panel.textContent(), /796,672 cached input tokens/);
        assert.equal(await panel.locator(".requestbars i").count(), 54);
        assert.match(await panel.textContent(), /Peak #54 · 30,666 tokens/);
        assert.match(
          await p.locator(".notebook ol").textContent(),
          /request 54 of 54/,
        );
        assert.match(
          await p.locator(".pathmeta").textContent(),
          /1\/1 checks passed/,
        );
        await panel.locator("summary").click();
        await panel.locator("tbody tr").first().waitFor({ state: "visible" });
        assert.equal(await panel.locator("tbody tr").count(), 54);
        await p.setViewportSize({ width, height: 980 });
        await p.evaluate(() => new Promise(requestAnimationFrame));
        assert(await panel.locator("table").isVisible());
        assert.equal(
          await p.evaluate(() => document.documentElement.scrollWidth),
          width,
        );
        assert.deepEqual(errors, []);
        await p.screenshot({
          path: path.join(output, "requests" + width + ".png"),
          fullPage: true,
        });
      }
      await p.close();
    }
  } finally {
    await b.close();
  }
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
