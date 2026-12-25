const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { chromium } = require("playwright");

async function confirmDeletion(page, locator, expectedName, method, pathname, english) {
  let requests = 0;
  let dialogs = 0;
  const observe = function (request) {
    if (request.method() === method && new URL(request.url()).pathname === pathname) requests++;
  };
  const dismiss = async function (dialog) {
    dialogs++;
    assert.ok(dialog.message().includes(expectedName), dialog.message());
    assert.ok(dialog.message().includes(english ? "Delete" : "删除"));
    await dialog.dismiss();
  };
  page.on("request", observe);
  page.once("dialog", dismiss);
  await locator.click();
  await page.waitForTimeout(150);
  assert.equal(dialogs, 1);
  assert.equal(requests, 0, "Cancel must not send a deletion request");
  page.once("dialog", async function (dialog) {
    dialogs++;
    assert.ok(dialog.message().includes(expectedName));
    await dialog.accept();
  });
  const [response] = await Promise.all([
    page.waitForResponse(function (response) { return response.request().method() === method && new URL(response.url()).pathname === pathname; }),
    locator.click(),
  ]);
  assert.ok(response.status() < 400);
  await page.waitForTimeout(150);
  assert.equal(dialogs, 2, "Exactly one confirmation for each click");
  assert.equal(requests, 1);
  page.off("request", observe);
}

module.exports = async function checkApp(context, page, base, fixture, fontPath) {
  await page.goto(base + "/?lang=en");
  await page.evaluate(async function () { await navigator.serviceWorker.ready; });
  await page.reload();
  await page.waitForFunction(function () { return !!navigator.serviceWorker.controller; });
  const manifest = await (await context.request.get(base + "/manifest.webmanifest")).json();
  assert.equal(manifest.name, "FNine");
  assert.equal(manifest.theme_color, "#244B43");
  assert.equal(manifest.icons.filter(function (icon) { return icon.purpose === "maskable"; }).length, 2);
  assert.equal(await page.title(), "FNine");
  assert.equal(await page.locator(".brand").innerText(), "FNine");
  assert.equal(await page.locator(".brand img").evaluate(function (image) { return image.complete && image.naturalWidth > 0; }), true);
  assert.equal(manifest.display, "standalone");
  for (const icon of manifest.icons) {
    const dimensions = await page.evaluate(function (src) {
      return new Promise(function (resolve, reject) {
        const image = new Image();
        image.onload = function () { resolve(image.width + "x" + image.height); };
        image.onerror = reject;
        image.src = src;
      });
    }, icon.src);
    assert.equal(dimensions, icon.sizes);
  }
  const cdp = await context.newCDPSession(page);
  const appManifest = await cdp.send("Page.getAppManifest");
  assert.deepEqual(appManifest.errors, []);
  assert.equal(JSON.parse(appManifest.data).start_url, "/");
  const installability = await cdp.send("Page.getInstallabilityErrors");
  assert.deepEqual(installability.installabilityErrors.filter(function (error) { return error.errorId !== "in-incognito"; }), [], "The application must meet Edge installation criteria");
  await cdp.detach();
  await page.evaluate(function () {
    const event = new Event("beforeinstallprompt", { cancelable: true });
    event.prompt = async function () { window.installPrompted = true; };
    event.userChoice = Promise.resolve({ outcome: "accepted" });
    window.dispatchEvent(event);
  });
  assert.equal(await page.locator("#install-app").isVisible(), true);
  await page.locator("#install-app").click();
  assert.equal(await page.evaluate(function () { return window.installPrompted; }), true);
  assert.equal(await page.locator("#install-app").isVisible(), false);
  await page.evaluate(function () {
    const event = new Event("beforeinstallprompt", { cancelable: true });
    event.prompt = async function () {};
    event.userChoice = Promise.resolve({ outcome: "accepted" });
    window.dispatchEvent(event);
    window.dispatchEvent(new Event("appinstalled"));
  });
  assert.equal(await page.locator("#install-app").isVisible(), false);

  for (const lang of ["en", "zh"]) {
    const uploaded = await context.request.post(base + "/upload", { multipart: { file: { name: "Confirm ' quoted.epub", mimeType: "application/epub+zip", buffer: fs.readFileSync(fixture) } } });
    assert.ok(uploaded.ok());
    const bookPath = new URL(uploaded.url()).pathname;
    const bookId = bookPath.split("/").pop();
    const endpoint = base + "/api/v1/books/" + bookId;
    const book = await (await context.request.get(endpoint)).json();
    const toc = await (await context.request.get(endpoint + "/toc")).json();
    const chapter = await (await context.request.get(endpoint + "/chapters/" + toc[0].index)).json();
    const selected = chapter.text.slice(0, 7);
    const bookmarkName = "A 'quoted' <bookmark> 中文";
    const bookmark = await (await context.request.post(endpoint + "/bookmarks", { data: { chapter: chapter.chapter, position: 0.1, name: bookmarkName } })).json();
    const annotation = await (await context.request.post(endpoint + "/annotations", { data: { chapter: chapter.chapter, selected_text: selected, position_start: 0, position_end: selected.length / chapter.text.length } })).json();
    await page.goto(base + bookPath + "?lang=" + lang);
    const bookmarkButton = page.locator(".bookmark-item .action-delete");
    await bookmarkButton.waitFor();
    await confirmDeletion(page, bookmarkButton, bookmarkName, "DELETE", "/api/book/" + bookId + "/bookmarks/" + bookmark.id, lang === "en");
    await page.waitForFunction(function () { return document.querySelectorAll(".bookmark-item").length === 0; });
    await page.locator("#book-annotations-tab").click();
    await confirmDeletion(page, page.locator(".annotation-delete-form button"), selected, "POST", "/api/book/" + bookId + "/annotations/" + annotation.id, lang === "en");
    assert.equal(await page.locator(".annotation-item").count(), 0);
    await page.locator(".book-actions summary").click();
    const bookForm = page.locator("form[data-delete-confirm]");
    const message = await bookForm.getAttribute("data-delete-confirm");
    assert.ok(message.includes(lang === "en" ? "reading progress, bookmarks and annotations" : "阅读进度、书签和批注"));
    await confirmDeletion(page, bookForm.locator("button"), book.title, "POST", bookPath + "/delete", lang === "en");
    assert.equal((await context.request.get(endpoint)).status(), 404);

    const fontName = "Confirm ' font.ttf";
    const fontUpload = await context.request.post(base + "/settings/fonts", { multipart: { font: { name: fontName, mimeType: "font/ttf", buffer: fs.readFileSync(fontPath) } } });
    assert.ok(fontUpload.ok());
    await page.goto(base + "/settings?lang=" + lang + "#fonts");
    const fontForm = page.locator(".font-delete").filter({ hasText: fontName });
    await confirmDeletion(page, fontForm.locator("button"), fontName, "POST", "/settings/fonts/delete", lang === "en");
    assert.equal(await page.locator(".font-delete").filter({ hasText: fontName }).count(), 0);
  }

  await page.goto(base + "/docs/");
  await page.locator(".swagger-ui .opblock").first().waitFor();
  assert.equal(await page.locator(".swagger-ui .opblock").count(), 16);
  await page.goto(base + "/?lang=en");
  const cached = await page.evaluate(async function () {
    const names = await caches.keys();
    return (await Promise.all(names.filter(function (name) { return name.startsWith("fnine-shell-"); }).map(async function (name) {
      return (await (await caches.open(name)).keys()).map(function (request) { return new URL(request.url).pathname; });
    }))).flat();
  });
  assert.ok(cached.includes("/static/offline.html"));
  assert.ok(cached.every(function (pathname) { return pathname.startsWith("/static/"); }));
  await context.setOffline(true);
  try {
    await page.goto(base + "/");
    assert.ok((await page.textContent("body")).includes("You are offline"));
    const writeFailed = await page.evaluate(async function () {
      try { await fetch("/api/progress", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }); return false; }
      catch (_) { return true; }
    });
    assert.equal(writeFailed, true, "Offline writes must fail instead of being queued or simulated");
  } finally { await context.setOffline(false); }
  await page.goto(base + "/");
  assert.equal((await page.textContent("body")).includes("You are offline"), false);
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "fnine-pwa-profile-"));
  let persistent;
  try {
    const executablePath = process.env.FNINE_BROWSER || (fs.existsSync("/usr/bin/chromium") ? "/usr/bin/chromium" : undefined);
    persistent = await chromium.launchPersistentContext(profile, { executablePath, headless: true, args: ["--no-sandbox"] });
    const appPage = await persistent.newPage();
    await appPage.goto(base + "/");
    await appPage.evaluate(async function () { await navigator.serviceWorker.ready; });
    const session = await persistent.newCDPSession(appPage);
    const result = await session.send("Page.getInstallabilityErrors");
    assert.deepEqual(result.installabilityErrors, [], "A regular Edge profile must allow PWA installation");
    await session.detach();
  } finally {
    if (persistent) await persistent.close();
    fs.rmSync(profile, { recursive: true, force: true });
  }
  console.log("App checks passed: bilingual deletion confirmation/cancel, manifest/icons, install lifecycle, local Swagger UI, static-only cache, offline navigation and failed writes.");
};
