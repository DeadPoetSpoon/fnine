const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const net = require("node:net");
const { spawn, spawnSync } = require("node:child_process");
const { chromium } = require("playwright");

async function dismissNote(page, action) {
  await page.locator("#endnote-dialog").evaluate(function (dialog) {
    delete dialog.dataset.closeComplete;
    dialog.addEventListener("close", function () { dialog.dataset.closeComplete = "true"; }, { once: true });
  });
  await action();
  await page.locator('#endnote-dialog[data-close-complete="true"]').waitFor({ state: "attached" });
}

async function waitForProgressSave(page, action) {
  const saved = page.waitForResponse(function (response) {
    return new URL(response.url()).pathname === "/api/progress" && response.request().method() === "POST" && response.ok();
  });
  await action();
  await saved;
  await page.waitForFunction(() => !document.getElementById("save-progress-btn").disabled);
}

async function checkReaderStatus(page, failed = false) {
  assert.equal(await page.locator("#reader-status").count(), 1);
  if (!failed) {
    await page.waitForFunction(function () {
      const status = document.getElementById("reader-status");
      return status.hidden && status.textContent === "" && !status.classList.contains("save-error");
    });
    assert.ok(await page.locator("#reader-status").evaluate(function (status) { return !!status.closest(".reader-toolbar") && status.getClientRects().length === 0; }), "Successful saves must not display a status or reserve toolbar space");
    return;
  }
  await page.waitForFunction(function () {
    const status = document.getElementById("reader-status");
    return !status.hidden && status.classList.contains("save-error") && status.textContent.trim().length > 0;
  });
  assert.ok(await page.locator("#reader-status").evaluate(function (status) {
    const toolbar = status.closest(".reader-toolbar");
    if (!toolbar) return false;
    const parent = toolbar.getBoundingClientRect();
    const bounds = status.getBoundingClientRect();
    return bounds.width > 0 && bounds.height > 0 && bounds.left >= parent.left && bounds.right <= parent.right && bounds.top >= parent.bottom && bounds.bottom <= window.innerHeight && parent.height === 52 && parent.right <= window.innerWidth;
  }), "Save status must stay visible below the fixed-height toolbar without resizing it");
}

async function checkNotePosition(page) {
  const failures = await page.evaluate(function () {
    const failures = [];
    const sample = document.createElement("div");
    sample.style.cssText = "position:fixed;top:0;left:0;font:20px/2 sans-serif;white-space:normal;";
    const anchor = document.querySelector("#chapter-text .fn-ref").closest(".note-anchor").cloneNode(true);
    const marker = anchor.querySelector(".fn-ref");
    marker.textContent = "123";
    marker.removeAttribute("data-note");
    const text = document.createTextNode("");
    sample.append(text, anchor);
    document.body.append(sample);
    for (const words of ["甲乙丙丁", "one two word"]) {
      text.textContent = words.slice(0, -1);
      anchor.firstChild.textContent = words.slice(-1);
      for (let width = 65; width <= 200; width++) {
        sample.style.width = width + "px";
        const preceding = document.createRange();
        preceding.selectNodeContents(anchor.firstChild);
        const reference = document.createRange();
        reference.selectNodeContents(marker);
        const word = preceding.getBoundingClientRect();
        const number = reference.getBoundingClientRect();
        if (number.left < word.right - 1 || number.left > word.right + 1 || number.top >= word.top || number.bottom >= word.bottom) {
          failures.push({ words, width, word: word.toJSON(), number: number.toJSON() });
          break;
        }
      }
      if (sample.textContent !== words + "123") failures.push("Note styling changed text coordinates");
    }
    sample.remove();
    return failures;
  });
  assert.deepEqual(failures, [], "Note markers must stay at the upper-right of their preceding text, including at line breaks");
}

async function checkSelect(locator) {
  const styles = await locator.evaluate(function (select) {
    const style = getComputedStyle(select);
    const optionStyle = getComputedStyle(select.options[0]);
    const bounds = select.getBoundingClientRect();
    return {
      appearance: style.appearance,
      radius: style.borderRadius,
      background: style.backgroundColor,
      optionBackground: optionStyle.backgroundColor,
      color: style.color,
      textColor: getComputedStyle(document.body).color,
      arrow: style.backgroundImage,
      padding: parseFloat(style.paddingRight),
      height: bounds.height,
      fits: bounds.left >= 0 && bounds.right <= window.innerWidth,
    };
  });
  assert.equal(styles.appearance, "none");
  assert.equal(styles.radius, "8px");
  assert.equal(styles.background, styles.optionBackground);
  assert.equal(styles.color, styles.textColor);
  assert.notEqual(styles.arrow, "none");
  assert.ok(styles.padding >= 32 && styles.height >= 44 && styles.fits);
}

async function checkEntryFooter(locator) {
  assert.ok(await locator.evaluate(function (footer) {
    const meta = footer.querySelector(".annotation-meta");
    const icons = Array.from(footer.querySelectorAll(".action-icon"));
    const bounds = footer.getBoundingClientRect();
    const metaBounds = meta.getBoundingClientRect();
    return icons.length === 2 && icons.every(function (icon) {
      const iconBounds = icon.getBoundingClientRect();
      const style = getComputedStyle(icon);
      return Math.abs(iconBounds.top + iconBounds.height / 2 - metaBounds.top - metaBounds.height / 2) < 1
        && iconBounds.right <= bounds.right + 1 && style.borderStyle === "none" && style.backgroundColor === "rgba(0, 0, 0, 0)"
        && icon.getAttribute("aria-label") && !icon.textContent.includes("Rename") && !icon.textContent.includes("Delete");
    }) && bounds.right <= window.innerWidth;
  }), "Metadata and borderless icon controls must share one line");
}

async function checkTextInput(locator) {
  assert.ok(await locator.evaluate(function (input) {
    const style = getComputedStyle(input);
    return style.borderRadius === "8px" && style.borderStyle === "solid" && style.boxShadow !== "none"
      && style.backgroundColor === getComputedStyle(document.querySelector("select")).backgroundColor
      && input.getBoundingClientRect().right <= window.innerWidth;
  }), "Text fields must share the library select's border, radius, shadow and theme");
}

async function run() {
  const root = path.resolve(__dirname, "..");
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "fnine-browser-"));
  const fixture = path.join(temporary, "fixture.epub");
  for (const args of [["build", "--locked"], ["test", "--locked", "browser_fixture", "--", "--ignored"]]) {
    const result = spawnSync("cargo", args, { cwd: root, env: { ...process.env, FNINE_TEST_EPUB: fixture }, stdio: "inherit" });
    assert.equal(result.status, 0, "Rust browser fixture/build failed");
  }
  const port = await new Promise(function (resolve) {
    const listener = net.createServer();
    listener.listen(0, "127.0.0.1", function () {
      const port = listener.address().port;
      listener.close(function () { resolve(port); });
    });
  });
  const base = `http://127.0.0.1:${port}`;
  const server = spawn(path.resolve(root, process.env.CARGO_TARGET_DIR || "target", "debug/fnine"), [], {
    cwd: root,
    env: { ...process.env, FNINE_HOST: "127.0.0.1", FNINE_PORT: String(port), FNINE_DATA_DIR: path.join(temporary, "data") },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let serverOutput = "";
  server.stdout.on("data", function (data) { serverOutput += data; });
  server.stderr.on("data", function (data) { serverOutput += data; });
  let browser;
  try {
    let ready = false;
    for (let attempt = 0; attempt < 100; attempt++) {
      try { ready = (await fetch(base)).ok; } catch (_) {}
      if (ready) break;
      await new Promise(function (resolve) { setTimeout(resolve, 100); });
    }
    assert.ok(ready, serverOutput);
    const executablePath = process.env.FNINE_BROWSER || (fs.existsSync("/usr/bin/chromium") ? "/usr/bin/chromium" : undefined);
    browser = await chromium.launch({ executablePath, headless: true, args: ["--no-sandbox"] });
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    context.setDefaultTimeout(12000);
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", function (error) { errors.push(error.message); });
    await page.goto(base + "/settings?lang=en");
    await page.locator(".login-form [name=display_name]").fill("Robin");
    await page.locator(".login-form [name=pin]").fill("4291");
    await page.locator(".login-form [name=confirm_pin]").fill("4291");
    await page.locator(".login-form button").click();
    await page.waitForURL("**/settings?lang=en");
    await require("./users.cjs")(page, base, browser);
    await page.locator('label').filter({ has: page.locator('[name="language"][value="en"]') }).click();
    await page.locator('label').filter({ has: page.locator('[name="theme"][value="dark"]') }).click();
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await page.waitForURL("**/settings?lang=en&theme=dark");
    const fontPath = [process.env.FNINE_TEST_FONT, "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf", "/usr/share/fonts/ttf-ia-writer/iAWriterQuattroS-Regular.ttf", "C:/Windows/Fonts/arial.ttf"].find(function (candidate) { return candidate && fs.existsSync(candidate); });
    assert.ok(fontPath, "Set FNINE_TEST_FONT to a valid TTF file for font-loading coverage");
    await page.locator('.settings-nav [href="#fonts"]').click();
    await page.locator("#font-upload-input").setInputFiles(fontPath);
    const customFont = page.locator('[name="font_family"]:not([value=""])').last();
    await customFont.waitFor({ state: "attached" });
    const fontId = await customFont.getAttribute("value");
    assert.match(fontId, /^[0-9a-f-]{36}\.ttf$/);
    await page.locator('.settings-nav [href="#reading"]').click();
    await customFont.locator("..").click();
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await page.waitForURL("**/settings?lang=en&theme=dark");
    await page.goto(base + "/upload");
    assert.equal(await page.locator("html").getAttribute("lang"), "en");
    assert.equal(await page.locator("html").getAttribute("data-theme"), "dark");
    await page.locator("#file-input").setInputFiles(fixture);
    await page.locator(".upload-form").getByRole("button", { name: "Upload" }).click();
    await page.waitForURL("**/book/*?lang=en&theme=dark");
    const bookPath = new URL(page.url()).pathname;
    assert.equal(await page.locator('#book-bookmarks-tab').getAttribute('aria-selected'), 'true');
    assert.equal(await page.locator('#book-annotations').isVisible(), false);
    await page.locator('#book-bookmarks-tab').focus();
    await page.keyboard.press('ArrowRight');
    assert.equal(await page.locator('#book-annotations-tab').getAttribute('aria-selected'), 'true');
    assert.equal(await page.locator('#bookmarks-section').isVisible(), false);
    assert.equal(await page.locator('#book-annotations .entry-empty').textContent(), 'No annotations yet');
    await page.reload();
    assert.equal(await page.locator('#book-annotations').isVisible(), true);
    await page.locator('#book-annotations-tab').focus();
    await page.keyboard.press('Home');
    assert.equal(await page.locator('#bookmarks-section').isVisible(), true);
    let progressWrites = 0;
    context.on("request", function (request) { if (new URL(request.url()).pathname === "/api/progress" && request.method() === "POST") progressWrites++; });
    await page.getByRole("link", { name: "Start Reading" }).click();
    await page.waitForURL("**/read/0?lang=en&theme=dark");
    assert.match(await page.locator(".chapter-title").textContent(), /Actual chapter title/);
    await checkReaderStatus(page);
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(progressWrites, 0);
    assert.equal(await page.locator("#jump-last-btn").count(), 0);
    const originalPage = await context.request.get(page.url());
    assert.ok(originalPage.ok());
    assert.ok(await page.evaluate(function (html) {
      const original = new DOMParser().parseFromString(html, "text/html");
      return original.getElementById("chapter-text").textContent === document.getElementById("chapter-text").textContent;
    }, await originalPage.text()), "Attaching note markers must preserve the exact chapter text");
    const repeatedReferences = page.locator('[data-note="note-0"]');
    assert.ok(await repeatedReferences.last().evaluate(function (reference) { return !reference.closest(".note-anchor"); }), "A paragraph-start reference must not attach to the preceding paragraph");
    assert.ok(await repeatedReferences.nth((await repeatedReferences.count()) - 2).evaluate(function (reference) {
      const anchor = reference.closest(".note-anchor");
      return anchor.firstChild.textContent === "😀" && anchor.querySelectorAll(".fn-ref").length === 2;
    }), "Adjacent references must remain together without splitting Unicode characters");
    await checkNotePosition(page);
    assert.ok(await page.evaluate(async function () {
      await document.fonts.load('18px "FnineCustom"');
      return Array.from(document.fonts).some(function (font) { return font.family === "FnineCustom" && font.status === "loaded"; });
    }));
    const reference = page.locator('[data-note="note-0"]').first();
    await reference.focus();
    await page.keyboard.press("Enter");
    assert.ok(await page.locator("#endnote-dialog").evaluate(function (dialog) { return dialog.open; }));
    assert.match(await page.locator("#endnote-body").textContent(), /The actual endnote text 中文/);
    await dismissNote(page, function () { return page.keyboard.press("Escape"); });
    assert.ok(await reference.evaluate(function (element) { return document.activeElement === element; }));
    await page.locator('[data-note="note-2"]').click();
    assert.match(await page.locator("#endnote-body").textContent(), /could not be found/);
    await dismissNote(page, function () { return page.getByRole("button", { name: "Close", exact: true }).click(); });
    const publisherNotes = [
      ["note-4", /The actual publisher-styled note body/],
      ["note-5", /The first unlinked note body/],
      ["note-6", /A different unlinked note body/],
    ];
    for (const [key, body] of publisherNotes) {
      const trigger = page.locator(`[data-note="${key}"]`).first();
      await trigger.focus();
      await page.keyboard.press("Enter");
      assert.match(await page.locator("#endnote-body").textContent(), body);
      assert.doesNotMatch(await page.locator("#endnote-body").textContent(), /\[17\]/);
      await dismissNote(page, function () { return page.keyboard.press("Escape"); });
      assert.ok(await trigger.evaluate(function (element) { return document.activeElement === element; }));
    }

    const bookId = bookPath.split("/").pop();
    await reference.scrollIntoViewIfNeeded();
    await page.waitForTimeout(650);
    assert.equal(progressWrites, 0);
    await waitForProgressSave(page, function () { return page.locator("#save-progress-btn").click(); });
    const current = await (await context.request.get(base + "/api/recent")).json();
    await reference.click();
    await page.waitForTimeout(650);
    const afterNote = await (await context.request.get(base + "/api/recent")).json();
    assert.equal(afterNote.progress.position, current.progress.position);
    await dismissNote(page, function () { return page.keyboard.press("Escape"); });

    await page.evaluate(function () {
      const node = document.getElementById("chapter-text").firstChild;
      const range = document.createRange(); range.setStart(node, 0); range.setEnd(node, 7);
      const selection = window.getSelection(); selection.removeAllRanges(); selection.addRange(range);
    });
    await page.locator("#annotate-selection").waitFor({ state: "visible" });
    await page.locator("#annotate-selection").click();
    await page.locator("#annotation-note").fill("Browser-created annotation");
    await checkSelect(page.locator("#annotation-color"));
    await page.locator("#annotation-color").selectOption("#a6d8ff");
    await page.getByRole("button", { name: "Confirm", exact: true }).click();
    await page.waitForFunction(function () { return !document.getElementById("annotation-dialog").open; });
    assert.ok(await page.locator("mark").count());
    const text = await page.locator("#chapter-text").textContent();
    const overlap = await context.request.post(base + `/api/book/${bookId}/annotations`, { data: { chapter: 0, selected_text: text.slice(3, 12), note: "Overlap", position_start: 3 / text.length, position_end: 12 / text.length, color: "#ffb3c6" } });
    assert.ok(overlap.ok());
    await page.reload();
    await checkReaderStatus(page);
    assert.ok(await page.locator("mark").count() >= 3);
    assert.equal(await page.locator("#chapter-text").textContent(), text);

    await page.evaluate(function () { window.scrollTo(0, document.documentElement.scrollHeight * 0.45); });
    await page.waitForTimeout(900);
    assert.equal(progressWrites, 1);
    await waitForProgressSave(page, function () { return page.locator("#save-progress-btn").click(); });
    const saved = await (await context.request.get(base + "/api/recent")).json();
    assert.ok(saved.progress.position > 0.2 && saved.progress.position < 0.8);
    await page.reload();
    await checkReaderStatus(page);
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(Number(await page.locator("#reader-app").getAttribute("data-position")), saved.progress.position);
    assert.ok(await page.evaluate(function () { return window.scrollY > 0; }));
    const restored = await (await context.request.get(base + "/api/recent")).json();
    assert.ok(Math.abs(restored.progress.position - saved.progress.position) < 0.02);
    assert.equal(progressWrites, 2);

    await page.locator("#add-bookmark-btn").click();
    await checkTextInput(page.locator("#bookmark-name"));
    await page.locator("#bookmark-dialog").getByRole("button", { name: "Save", exact: true }).click();
    await page.waitForFunction(function () { return !document.getElementById("bookmark-dialog").open; });
    await page.locator("#bookmarks-tab").click();
    await page.locator(".bookmark-item").first().waitFor();
    assert.match(await page.locator(".bookmark-link").first().textContent(), /Actual chapter title · \d+%/);
    const bookmarksBefore = await (await context.request.get(base + `/api/book/${bookId}/bookmarks`)).json();
    const firstBookmark = bookmarksBefore.items[0];
    assert.equal(await page.locator(".bookmark-item button, .bookmark-item .annotation-meta").count(), 0);
    await page.goto(base + bookPath);
    await page.locator(".bookmark-item").first().waitFor();
    await checkEntryFooter(page.locator(".bookmark-footer").first());
    await page.locator(".bookmark-item").first().getByRole("button", { name: "Rename", exact: true }).click();
    await page.locator("#bookmark-name").fill("Named bookmark 中文");
    await page.locator("#bookmark-dialog").getByRole("button", { name: "Save", exact: true }).click();
    await page.getByRole("link", { name: "Named bookmark 中文", exact: true }).waitFor();
    assert.equal(progressWrites, 2);
    await page.goto(base + bookPath + "/read/0");
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });

    const otherContext = await browser.newContext({ viewport: { width: 390, height: 844 } });
    const otherPage = await otherContext.newPage();
    assert.ok((await otherContext.request.post(base + "/login", { form: { member_id: "owner", pin: "4291" } })).ok());
    otherPage.on("pageerror", function (error) { errors.push(error.message); });
    let otherWrites = 0;
    otherContext.on("request", function (request) { if (new URL(request.url()).pathname === "/api/progress" && request.method() === "POST") otherWrites++; });
    // Change both family and size so restoring a scroll percentage cannot pass.
    const preferences = { language: "en", theme: "dark", font_family: "", font_size: "26" };
    assert.ok((await otherContext.request.post(base + "/settings", { form: preferences })).ok());
    await otherPage.goto(base + bookPath + "/read");
    await otherPage.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(Number(await otherPage.locator("#reader-app").getAttribute("data-position")), saved.progress.position);
    assert.ok(await otherPage.locator("#chapter-text").evaluate(function (text, position) {
      const walker = document.createTreeWalker(text, NodeFilter.SHOW_TEXT);
      let offset = Math.round(text.textContent.length * position);
      while (walker.nextNode()) {
        const node = walker.currentNode;
        if (offset <= node.length) {
          const range = document.createRange();
          range.setStart(node, offset);
          range.collapse(true);
          const y = range.getBoundingClientRect().top;
          return getComputedStyle(text).fontSize === "26px" && Math.abs(y - innerHeight * 0.3) < 2;
        }
        offset -= node.length;
      }
      return false;
    }, saved.progress.position), "Restored text should stay at the reading line after a font and viewport change");
    assert.ok((await otherContext.request.post(base + "/settings", {
      form: { ...preferences, font_size: "18", font_family: fontId },
    })).ok());
    await otherPage.evaluate(function () { window.scrollTo(0, 0); });
    await waitForProgressSave(otherPage, function () { return otherPage.locator("#save-progress-btn").click(); });
    const latest = await (await context.request.get(base + "/api/recent")).json();
    assert.ok(latest.progress.position < saved.progress.position);
    await page.evaluate(function () {
      document.dispatchEvent(new Event("visibilitychange"));
      window.dispatchEvent(new Event("pagehide"));
      window.scrollBy(0, 600);
    });
    await page.waitForTimeout(700);
    assert.equal((await (await context.request.get(base + "/api/recent")).json()).progress.position, latest.progress.position);
    assert.equal(Number(await page.locator("#reader-app").getAttribute("data-position")), saved.progress.position);
    assert.equal(await page.locator("#jump-progress-btn").isVisible(), false);
    await page.locator(".reader-toolbar summary").click();
    await page.locator("#jump-progress-btn").click();
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(Number(await page.locator("#reader-app").getAttribute("data-position")), latest.progress.position);
    assert.equal(progressWrites, 2);
    await page.locator("#bookmarks-tab").click();
    await page.getByRole("link", { name: "Named bookmark 中文", exact: true }).waitFor();
    await page.getByRole("link", { name: "Named bookmark 中文", exact: true }).click();
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(Number(await page.locator("#reader-app").getAttribute("data-position")), firstBookmark.position);
    assert.equal(progressWrites, 2);
    await page.reload();
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(progressWrites, 2);
    await page.goto(base + bookPath + "/read");
    await page.waitForFunction(function () { return !document.getElementById("save-progress-btn").disabled; });
    assert.equal(Number(await page.locator("#reader-app").getAttribute("data-position")), latest.progress.position);
    assert.equal(otherWrites, 1);
    await otherContext.close();

    await page.setViewportSize({ width: 390, height: 844 });
    await checkNotePosition(page);
    await page.evaluate(function () { localStorage.removeItem("fnine-sidebar"); });
    await page.reload();
    await page.locator("#toc-open-btn").click();
    assert.ok(await page.locator("#toc-sidebar").evaluate(function (sidebar) { return sidebar.classList.contains("open") && sidebar.getBoundingClientRect().left >= 0; }));
    await page.keyboard.press("Escape");
    assert.ok(await page.locator("#toc-sidebar").evaluate(function (sidebar) { return sidebar.hidden; }));
    await checkReaderStatus(page);
    await page.locator('[data-note="note-0"]').first().click();
    assert.ok(await page.locator("#endnote-dialog").evaluate(function (dialog) { return dialog.getBoundingClientRect().width < window.innerWidth; }));
    assert.ok(await page.locator("#endnote-dialog").evaluate(function (dialog) { return dialog.scrollHeight > dialog.clientHeight; }));
    await page.locator("#endnote-dialog").evaluate(function (dialog) { dialog.scrollTop = dialog.scrollHeight; });
    assert.ok(await page.locator("#endnote-dialog").evaluate(function (dialog) { return dialog.scrollTop > 0; }));
    await dismissNote(page, function () { return page.keyboard.press("Escape"); });

    await page.goto(base + bookPath);
    await page.locator('#book-annotations-tab').click();
    await page.locator(".annotation-edit-toggle").first().click();
    await checkSelect(page.locator('.annotation-edit select').first());
    await checkTextInput(page.locator(".annotation-edit textarea").first());
    await page.locator(".annotation-edit").first().locator("textarea").fill("Edited in browser");
    await page.locator(".annotation-edit").first().getByRole("button", { name: "Save", exact: true }).click();
    await page.waitForFunction(function () { return document.body.textContent.includes("Edited in browser"); });
    assert.equal(await page.locator('#book-annotations').isVisible(), true);
    assert.equal(await page.locator('#bookmarks-section').isVisible(), false);
    const exported = await context.request.get(base + bookPath + "/annotations/export");
    assert.equal(exported.status(), 404);
    for (let index = 0; index < 10; index++) {
      const bookmark = await context.request.post(base + `/api/book/${bookId}/bookmarks`, { data: { chapter: 0, position: index / 10, name: `Bookmark ${index}` } });
      assert.equal(bookmark.status(), 201);
      const annotation = await context.request.post(base + `/api/book/${bookId}/annotations`, { data: { chapter: 0, selected_text: `Additional quote ${index}`, position_start: 0.1, position_end: 0.2 } });
      assert.ok(annotation.ok());
    }
    await page.goto(base + bookPath + "?annotation_page=2&bookmark_page=2&lang=en&theme=dark");
    await page.waitForFunction(function () { return document.getElementById("bookmarks-page").textContent.startsWith("2 / 2"); });
    assert.equal(await page.locator(".annotation-item").count(), 2);
    assert.equal(await page.locator(".bookmark-item").count(), 1);
    assert.match(await page.locator(".bookmark-link").textContent(), /Named bookmark 中文/);
    await page.locator("#bookmarks-prev").click();
    await page.waitForFunction(function () { return document.querySelectorAll(".bookmark-item").length === 10; });
    assert.equal(new URL(page.url()).searchParams.get("annotation_page"), "2");
    await page.locator('#book-annotations-tab').click();
    await page.locator(".annotations-section").filter({ has: page.locator(".annotations-list") }).getByRole("link", { name: "Previous page", exact: true }).click();
    await page.waitForFunction(function () { return document.querySelectorAll(".bookmark-item").length === 10; });
    assert.equal(await page.locator(".annotation-item").count(), 10);
    assert.equal(new URL(page.url()).searchParams.get("bookmark_page"), "1");
    assert.equal(await page.locator('#book-annotations').isVisible(), true);
    for (const width of [390, 320]) {
      await page.setViewportSize({ width, height: 844 });
      await checkEntryFooter(page.locator(".annotation-footer").first());
      await page.locator('#book-bookmarks-tab').click();
      await checkEntryFooter(page.locator(".bookmark-footer").first());
      await page.locator('#book-annotations-tab').click();
      assert.ok(await page.locator(".annotation-item").first().evaluate(function (item) {
        const body = item.querySelector(".annotation-body").getBoundingClientRect();
        const bounds = item.getBoundingClientRect();
        return body.width >= bounds.width - 30 && document.documentElement.scrollWidth <= window.innerWidth;
      }), "Annotation controls must not squeeze the text on mobile");
      await page.locator(".annotation-edit-toggle").first().click();
      assert.ok(await page.locator(".annotation-edit").first().evaluate(function (form) { return form.getBoundingClientRect().right <= window.innerWidth; }));
      await page.locator(".annotation-edit-toggle").first().click();
    }
    await page.locator(".annotation-item").first().screenshot({ path: path.join(root, "target/annotation-row-mobile.png") });
    await page.locator('#book-bookmarks-tab').click();
    await page.locator(".bookmark-item").first().screenshot({ path: path.join(root, "target/bookmark-row-mobile.png") });
    await page.locator("#bookmarks-next").click();
    await page.waitForFunction(function () { return document.querySelectorAll(".bookmark-item").length === 1; });
    page.once("dialog", function (dialog) { dialog.accept(); });
    await page.locator(".bookmark-item").getByRole("button", { name: "Delete", exact: true }).click();
    await page.waitForFunction(function () { return document.getElementById("bookmarks-page").textContent.startsWith("1 / 1"); });
    assert.equal(await page.locator(".bookmark-item").count(), 10);

    await page.locator('#book-annotations-tab').click();
    page.once("dialog", function (dialog) { dialog.accept(); });
    await Promise.all([
      page.waitForEvent('framenavigated', function (frame) { return frame === page.mainFrame(); }),
      page.locator('.annotation-delete-form').first().getByRole('button', { name: 'Delete', exact: true }).click(),
    ]);
    assert.equal(new URL(page.url()).searchParams.get('tab'), 'annotations');
    assert.equal(await page.locator('#book-annotations').isVisible(), true);
    assert.equal(await page.locator('#bookmarks-section').isVisible(), false);
    assert.equal(await page.locator('.annotation-item').count(), 10);

    await page.goto(base + bookPath + "/read/4?lang=en");
    await page.locator("#toc-open-btn").click();
    await page.locator("#bookmarks-tab").click();
    await page.waitForFunction(function () { return document.querySelectorAll(".bookmark-item").length === 10; });
    assert.equal(await page.locator(".bookmark-item button, .bookmark-item .annotation-meta").count(), 0);
    await page.keyboard.press("Escape");
    await page.evaluate(function () { window.scrollTo(0, document.documentElement.scrollHeight); });
    await page.waitForTimeout(700);
    const finishedBefore = await context.request.get(base + "/?status=finished");
    assert.doesNotMatch(await finishedBefore.text(), /class="book-card"/);
    page.once("dialog", function (dialog) { dialog.accept(); });
    await page.getByRole("button", { name: "Mark as finished", exact: true }).click();
    await page.waitForFunction(function () { return !document.querySelector("[data-book-status]"); });
    await page.goto(base + "/?status=finished&lang=en");
    assert.equal(await page.locator(".book-card").count(), 1);
    await page.goto(base + bookPath + "?lang=en");
    await page.getByRole("button", { name: "Mark as reading", exact: true }).click();
    await page.getByRole("button", { name: "Mark as finished", exact: true }).waitFor();
    await page.goto(base + "/?status=reading&sort=last_read");
    assert.ok(await page.locator(".continue-reading").count());
    assert.equal(await page.locator(".book-card").count(), 1);
    for (const theme of ["light", "dark", "sepia"]) {
      await page.goto(base + `/?lang=zh&theme=${theme}`);
      for (const width of [1280, 390, 320]) {
        await page.setViewportSize({ width, height: 900 });
        await checkSelect(page.locator("#library-sort"));
        assert.equal(await page.locator("#library-status a").count(), 4);
        assert.equal(await page.locator("#library-status [aria-current]").count(), 1);
        assert.ok(await page.locator(".library-controls").evaluate(function (controls) {
          const bottoms = Array.from(controls.querySelectorAll("select, input[type=search]")).map(function (element) { return element.getBoundingClientRect().bottom; });
          return document.documentElement.scrollWidth <= window.innerWidth && (window.innerWidth <= 480 || Math.max(...bottoms) - Math.min(...bottoms) < 1);
        }));
      }
    }
    await page.locator("#library-sort").selectOption("last_read");
    await page.waitForURL(/sort=last_read/);
    assert.equal(await page.locator("#library-sort").inputValue(), "last_read");
    await page.locator("#library-sort").focus();
    await page.keyboard.press("Tab");
    assert.ok(await page.locator("#library-status a").first().evaluate(function (select) {
      return document.activeElement === select && getComputedStyle(select).outlineStyle !== "none";
    }));
    await page.emulateMedia({ forcedColors: "active" });
    assert.equal(await page.locator("#library-sort").evaluate(function (select) { return getComputedStyle(select).appearance; }), "auto");
    await page.emulateMedia({ forcedColors: "none" });

    await page.goto(base + bookPath + "/read/0");
    await checkReaderStatus(page);
    await page.route("**/api/progress", function (route) { return route.fulfill({ status: 500, body: "simulated failure" }); });
    await page.evaluate(function () { window.scrollBy(0, 500); });
    await page.locator("#save-progress-btn").click();
    await page.waitForFunction(function () { return document.getElementById("reader-status").classList.contains("save-error"); });
    await checkReaderStatus(page, true);
    await page.unroute("**/api/progress");
    await waitForProgressSave(page, function () { return page.locator("#save-progress-btn").click(); });
    await checkReaderStatus(page);
    for (const [chapter, language, expected] of [
      [1, "en", "Actual chapter title (continued)"],
      [2, "en", "Actual chapter title (continued 2)"],
      [2, "zh", "Actual chapter title (续 2)"],
      [3, "en", "Next chapter"],
      [4, "en", "Next chapter (continued)"],
      [1, "en", "Actual chapter title (continued)"],
    ]) {
      await page.goto(base + bookPath + `/read/${chapter}?lang=${language}`);
      assert.equal(await page.locator(".chapter-title").textContent(), expected);
      assert.equal(await page.locator(".toc-item.active").textContent(), expected);
      assert.equal(await page.locator("#reader-app").getAttribute("data-chapter"), String(chapter));
    }
    if (process.env.FNINE_TEST_BOOKS) {
      const directory = path.resolve(process.env.FNINE_TEST_BOOKS);
      for (const filename of fs.readdirSync(directory).filter(function (filename) { return filename.endsWith(".epub"); })) {
        const upload = await context.request.post(base + "/upload", { multipart: { file: { name: filename, mimeType: "application/epub+zip", buffer: fs.readFileSync(path.join(directory, filename)) } } });
        assert.ok(upload.ok(), `Real EPUB upload failed: ${filename}`);
        const realBook = new URL(upload.url()).pathname;
        await page.goto(base + realBook + "/read/0");
        const chapters = await page.locator(".toc-list a").evaluateAll(function (links) { return links.map(function (link) { return link.href; }); });
        let checked = false;
        for (const chapter of chapters) {
          const response = await context.request.get(chapter);
          assert.ok(response.ok());
          if (!(await response.text()).includes('data-note="')) continue;
          await page.goto(chapter);
          const trigger = page.locator("[data-note]").first();
          const key = await trigger.getAttribute("data-note");
          const expected = await page.locator(`#${key}`).evaluate(function (template) { return template.content.querySelector(".note-body").textContent; });
          assert.ok(expected.trim().length > 1);
          assert.doesNotMatch(expected, /could not be found/);
          await trigger.click();
          assert.equal(await page.locator("#endnote-body .note-body").textContent(), expected);
          assert.ok(await page.locator("#endnote-dialog").evaluate(function (dialog) { return dialog.open; }));
          await dismissNote(page, function () { return page.keyboard.press("Escape"); });
          checked = true;
          console.log(`Real EPUB popup passed: ${filename}`);
          break;
        }
        assert.ok(checked, `No real EPUB note popup checked: ${filename}`);
      }
    }
    await require("./shelf.cjs")(page, base, bookPath, fixture);
    await page.setViewportSize({ width: 1280, height: 900 });
    await require("./app.cjs")(context, page, base, fixture, fontPath);
    assert.deepEqual(errors, []);
    console.log("Chromium checks passed: endnotes, fonts, preferences, annotations, manual progress, multi-device restore, bookmarks, pagination, manual completion, mobile layout, export removal, save failures.");
  } catch (error) {
    console.error(serverOutput);
    throw error;
  } finally {
    if (browser) await browser.close();
    server.kill("SIGTERM");
    await new Promise(function (resolve) { if (server.exitCode !== null) resolve(); else server.once("exit", resolve); });
    fs.rmSync(temporary, { recursive: true, force: true });
  }
}
run().catch(function (error) { console.error(error); process.exitCode = 1; });
