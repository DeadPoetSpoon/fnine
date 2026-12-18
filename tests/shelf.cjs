const assert = require("node:assert/strict");
const fs = require("node:fs");

async function checkLayouts(page, base, bookPath) {
  for (const lang of ["en", "zh"]) {
    for (const theme of ["light", "dark", "sepia"]) {
      for (const path of ["/", bookPath, bookPath + "/read/0", "/upload", "/settings"]) {
        await page.goto(base + path + "?lang=" + lang + "&theme=" + theme);
        await page.evaluate(() => window.dispatchEvent(new Event("beforeinstallprompt", { cancelable: true })));
        for (const width of [1440, 1024, 768, 390, 320]) {
          await page.setViewportSize({ width, height: 844 });
          await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
          const issues = await page.evaluate(() => {
            const failures = [];
            const rect = selector => document.querySelector(selector)?.getBoundingClientRect();
            if (document.documentElement.scrollWidth > innerWidth) failures.push("horizontal overflow");
            for (const control of document.querySelectorAll("button, input, a, select, summary")) {
              const bounds = control.getBoundingClientRect();
              if (bounds.width && (bounds.left < -1 || bounds.right > innerWidth + 1)) {
                failures.push(control.outerHTML.slice(0, 100));
              }
            }
            const reader = rect("#chapter-text");
            if (reader) {
              if (reader.width > 720 || reader.width < 200) failures.push("reader width");
              if (rect(".reader-toolbar").height !== 52 || rect(".navbar")) failures.push("toolbar");
              if (innerWidth < 768 && rect("#toc-sidebar").width) failures.push("open drawer");
            }
            const grid = document.querySelector(".book-grid");
            if (grid) {
              const expected = innerWidth < 640 ? 2 : innerWidth < 800 ? 3 : innerWidth < 1024 ? 4 : 5;
              if (getComputedStyle(grid).gridTemplateColumns.split(" ").length !== expected) failures.push("columns");
              if (rect(".book-cover-placeholder").height < 80) failures.push("fallback cover");
            }
            if (innerWidth < 640 && rect(".settings-page") && !rect("#mobile-install #install-app")?.width) {
              failures.push("mobile install");
            }
            return failures;
          });
          assert.deepEqual(issues, [], [lang, theme, path, width].join(" "));
        }
      }
    }
  }
}

async function checkUpload(page, base) {
  await page.goto(base + "/upload?lang=en");
  const input = page.locator("#file-input");
  const submit = page.locator(".upload-form [type=submit]");
  await page.locator(".settings-link").focus();
  await page.keyboard.press("Tab");
  assert.ok(await input.evaluate(element => document.activeElement === element));
  assert.equal(await submit.isEnabled(), false);
  await input.setInputFiles({ name: "broken.txt", mimeType: "text/plain", buffer: Buffer.from("invalid") });
  assert.ok(await page.locator("#upload-error").innerText());
  assert.equal(await submit.isEnabled(), false);
  async function drop(name) {
    await page.locator(".file-dropzone").evaluate((zone, filename) => {
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(new File(["not an epub"], filename, { type: "application/epub+zip" }));
      zone.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer }));
    }, name);
  }
  await drop("Book.EPUB");
  assert.match(await page.locator("#file-name").innerText(), /Book.EPUB/);
  assert.ok(await submit.isEnabled());
  await page.locator("#remove-file").click();
  assert.equal(await input.inputValue(), "");
  await drop("invalid.epub");
  await submit.click();
  await page.locator("#upload-error:not(:empty)").waitFor();
  assert.match(await page.locator("#upload-error").innerText(), /valid EPUB/);
  assert.ok(await submit.isEnabled());
  let requests = 0;
  const handler = async route => {
    requests++;
    await route.fulfill({ status: 413, body: "Too large" });
  };
  await page.route("**/upload?*", handler);
  await submit.evaluate(button => {
    button.click();
    button.form.requestSubmit();
  });
  await page.locator("#upload-error").filter({ hasText: "50 MiB" }).waitFor();
  assert.equal(requests, 1);
  await page.unroute("**/upload?*", handler);
}

async function checkPaging(page, base, fixture) {
  const file = { name: "shelf.epub", mimeType: "application/epub+zip", buffer: fs.readFileSync(fixture) };
  for (let i = 0; i < 30; i++) {
    const upload = await page.request.post(base + "/upload", { multipart: { file } });
    assert.ok(upload.ok());
  }
  await page.goto(base + "/?lang=en&theme=sepia&q=fixture+book&sort=title");
  assert.equal(await page.locator(".book-card").count(), 30);
  await page.getByRole("link", { name: "Next page" }).click();
  const params = new URL(page.url()).searchParams;
  assert.equal(params.get("q"), "fixture book");
  assert.equal(params.get("sort"), "title");
  assert.equal(params.get("theme"), "sepia");
  assert.equal(params.get("page"), "2");
  assert.equal(await page.locator(".book-card").count(), 1);
  await page.locator('#library-status [href*="status=reading"]').click();
  assert.equal(new URL(page.url()).searchParams.has("page"), false);
  assert.equal(await page.locator(".shelf-pages").count(), 0);
}

module.exports = async function checkShelf(page, base, bookPath, fixture) {
  await checkLayouts(page, base, bookPath);
  await checkUpload(page, base);

  await page.goto(base + "/?lang=en&theme=sepia");
  const search = page.getByRole("searchbox");
  await search.fill("TeSt AuThOr");
  await search.press("Enter");
  await page.waitForURL(/q=TeSt\+AuThOr/);
  assert.equal(await page.locator(".book-card").count(), 1);
  await page.locator('#library-status [href*="status=unread"]').click();
  assert.equal(new URL(page.url()).searchParams.get("q"), "TeSt AuThOr");
  assert.equal(await page.locator(".book-card").count(), 0);
  await page.getByRole("link", { name: "Clear filters" }).click();
  assert.equal(await search.inputValue(), "");
  assert.equal(await page.locator(".continue-reading").count(), 1);
  await page.locator(".book-card .book-cover-link").click();
  assert.equal(new URL(page.url()).pathname, bookPath);
  await page.getByRole("link", { name: "Continue reading" }).click();
  await page.waitForURL(/\/read\/\d+/);
  await page.locator("#toc-open-btn").click();
  await page.locator(".toc-shade").click({ position: { x: 290, y: 150 } });
  assert.equal(await page.locator("#toc-sidebar").isVisible(), false);
  assert.ok(await page.locator("#toc-open-btn").evaluate(button => document.activeElement === button));

  await page.goto(base + "/settings?lang=en&theme=dark");
  const size = page.locator("#font-size");
  const initialSize = await size.inputValue();
  const preview = page.locator("#reading-preview");
  await page.locator('input[name=theme][value=light]').check();
  await size.press("End");
  assert.equal(await preview.getAttribute("data-theme"), "light");
  assert.equal(await preview.evaluate(element => getComputedStyle(element).backgroundColor), "rgb(255, 254, 251)");
  assert.equal(await preview.evaluate(element => getComputedStyle(element).fontSize), "32px");
  await page.getByRole("link", { name: "Cancel" }).click();
  await page.goto(base + "/settings");
  assert.equal(await size.inputValue(), initialSize);
  assert.equal(await preview.getAttribute("data-theme"), "dark");
  await checkPaging(page, base, fixture);
  console.log("Shelf checks passed: 150 layouts, keyboard and drop uploads, search, resume, drawer and unsaved previews.");
};
