(function () {
  "use strict";
  const form = document.querySelector(".settings-form");
  const preview = document.getElementById("reading-preview");
  const warning = document.getElementById("font-warning");
  const error = document.getElementById("font-error");
  const upload = document.getElementById("font-upload-input");
  const links = Array.from(document.querySelectorAll(".settings-nav a"));
  const messages = document.getElementById("user-feedback");
  function showPanel() {
    const active = links.find(link => link.hash === location.hash) || links[0];
    for (const link of links) {
      const selected = link === active;
      if (selected) link.setAttribute("aria-current", "location");
      else link.removeAttribute("aria-current");
      document.getElementById(link.hash.slice(1)).hidden = !selected;
    }
    messages.textContent = "";
  }
  window.addEventListener("hashchange", showPanel);
  showPanel();

  document.addEventListener("submit", async function (event) {
    const target = event.target;
    if (!target.matches(".user-form")) return;
    event.preventDefault();
    if (target.hasAttribute("aria-busy")) return;
    const button = event.submitter;
    const deleting = !!button?.dataset.confirm;
    if (deleting && !window.fnineConfirmDelete(button.dataset.confirm, button.dataset.name)) return;
    const data = Object.fromEntries(new FormData(target));
    const status = target.querySelector("[role=status]");
    messages.textContent = "";
    status.className = "save-error";
    status.textContent = "";
    if ("confirm_pin" in data && data.confirm_pin !== data.pin) {
      status.textContent = messages.dataset.mismatch;
      return;
    }
    delete data.confirm_pin;
    target.setAttribute("aria-busy", "true");
    target.inert = true;
    try {
      const response = await fetch(target.action, {
        method: deleting ? "DELETE" : target.dataset.method,
        headers: { "Content-Type": "application/json" },
        body: deleting ? undefined : JSON.stringify(data)
      });
      if (response.status === 401) { location.assign("/login"); return; }
      if (!response.ok) {
        const { error } = await response.json();
        status.textContent = messages.dataset[error] || messages.dataset.failed;
        return;
      }
      // Keep the unsaved reading preview intact when account data changes.
      const page = await fetch(location.href);
      if (!page.ok || page.redirected) { location.reload(); return; }
      const result = new DOMParser().parseFromString(await page.text(), "text/html");
      const own = !!target.closest("#account");
      for (const id of own ? ["member-session", "account", "users"] : ["users"]) {
        const node = document.getElementById(id);
        const fresh = result.getElementById(id);
        if (node && fresh) node.replaceChildren(...fresh.children);
      }
      messages.textContent = messages.dataset.saved;
      document.querySelector(own ? "#account input" : "#users summary")?.focus({ preventScroll: true });
    } catch (_) {
      status.textContent = messages.dataset.failed;
    } finally {
      target.removeAttribute("aria-busy");
      target.inert = false;
    }
  });

  let currentFont;
  let face;

  async function update() {
    const { theme, font_family, font_size } = form.elements;
    preview.dataset.theme = theme.value;
    preview.style.fontSize = font_size.value + "px";
    document.getElementById("fs-val").value = preview.style.fontSize;
    const id = font_family.value;
    if (id === currentFont) return;
    currentFont = id;
    warning.textContent = "";
    preview.style.removeProperty("font-family");
    if (face) document.fonts.delete(face);
    if (!id) return;
    const selected = new FontFace("FNinePreview", 'url("/fonts/' + encodeURIComponent(id) + '")');
    face = selected;
    try {
      await selected.load();
      if (selected !== face || currentFont !== id) return;
      document.fonts.add(selected);
      preview.style.fontFamily = "FNinePreview, var(--serif)";
    } catch (_) {
      if (currentFont === id) warning.textContent = warning.dataset.error;
    }
  }

  form.addEventListener("input", update);
  update();
  if (!upload) return;
  upload.addEventListener("change", function () {
    if (upload.files.length) upload.form.requestSubmit();
  });

  // Refresh only the two font lists. A separate font operation must not save or
  // discard uncommitted theme, language and size changes.
  const manager = document.querySelector(".font-management");
  document.addEventListener("submit", async function (event) {
    const target = event.target;
    if (!manager.contains(target) || event.defaultPrevented) return;
    event.preventDefault();
    if (manager.hasAttribute("aria-busy")) return;
    const data = new FormData(target);
    const body = target === upload.form ? data : new URLSearchParams(data);
    manager.setAttribute("aria-busy", "true");
    manager.inert = true;
    error.textContent = "";
    try {
      const response = await fetch(target.action, { method: "POST", body: body });
      if (!response.ok) throw new Error();
      const parser = new DOMParser();
      let result = parser.parseFromString(await response.text(), "text/html");
      if (result.documentElement.lang !== document.documentElement.lang) {
        const localized = await fetch(location.href);
        if (!localized.ok) throw new Error();
        result = parser.parseFromString(await localized.text(), "text/html");
      }
      const selected = form.elements.font_family.value;
      for (const id of ["font-options", "font-list"]) {
        document.getElementById(id).replaceChildren(...result.getElementById(id).children);
      }
      const radios = Array.from(form.querySelectorAll("[name=font_family]"));
      (radios.find(function (radio) { return radio.value === selected; }) || radios[0]).checked = true;
      update();
    } catch (_) { error.textContent = error.dataset.error; }
    finally {
      upload.value = "";
      manager.removeAttribute("aria-busy");
      manager.inert = false;
      upload.focus({ preventScroll: true });
    }
  });
})();
