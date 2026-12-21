(function () {
  "use strict";
  window.fnineConfirmDelete = function (message, name) {
    return window.confirm(message + "\n\n" + name);
  };
  document.addEventListener("submit", function (event) {
    const form = event.target.closest("form[data-delete-confirm]");
    if (form && !window.fnineConfirmDelete(form.dataset.deleteConfirm, form.dataset.deleteName)) {
      event.preventDefault();
    }
  });

  document.querySelectorAll(".nav-inner a:not(.brand)").forEach(function (link) {
    const path = new URL(link.href).pathname;
    if (path === location.pathname || (path === "/" && location.pathname.startsWith("/book/"))) {
      link.setAttribute("aria-current", "page");
    }
  });
  document.querySelectorAll("time[datetime]").forEach(function (time) {
    const date = new Date(time.dateTime);
    const options = { dateStyle: "medium" };
    if (time.hasAttribute("data-with-time")) options.timeStyle = "short";
    time.textContent = date.toLocaleString(document.documentElement.lang, options);
  });

  const memberSession = document.getElementById("member-session");
  const memberLogin = document.getElementById("member-login");
  if (memberSession && memberLogin) {
    fetch("/api/session", { headers: { Accept: "application/json" }, credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw new Error("No active session");
        return response.json();
      })
      .then(function (payload) {
        const member = payload.member || payload;
        const name = member.name || member.display_name || "";
        const role = member.role || "";
        if (!name) throw new Error("Invalid session");
        document.getElementById("member-session-name").textContent = name;
        document.getElementById("member-session-role").textContent = role;
        memberSession.hidden = false;
      })
      .catch(function () {
        memberLogin.hidden = false;
      });
  }

  const sort = document.getElementById("library-sort");
  sort?.addEventListener("change", function () { sort.form.requestSubmit(); });
  document.addEventListener("click", function (event) {
    document.querySelectorAll(".more-menu[open]").forEach(function (menu) {
      if (!menu.contains(event.target) || event.target.closest("a, button[type=button], [data-action]")) menu.open = false;
    });
  });
  document.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;
    const menu = document.querySelector(".more-menu[open]");
    if (menu) {
      menu.open = false;
      menu.querySelector("summary").focus();
    }
  });

  if ("serviceWorker" in navigator && window.isSecureContext) {
    navigator.serviceWorker.register("/sw.js").catch(function () {});
  }
  const button = document.getElementById("install-app");
  if (!button) return;
  const slot = document.getElementById("mobile-install");
  if (slot) {
    const mobile = window.matchMedia("(max-width: 639px)");
    const nav = button.parentElement;
    function placeButton() {
      if (mobile.matches) slot.append(button);
      else nav.insertBefore(button, nav.querySelector(".settings-link"));
    }
    mobile.addEventListener("change", placeButton);
    placeButton();
  }
  const standalone = window.matchMedia("(display-mode: standalone)");
  let installPrompt;
  window.addEventListener("beforeinstallprompt", function (event) {
    event.preventDefault();
    installPrompt = event;
    button.hidden = standalone.matches;
  });
  button.addEventListener("click", async function () {
    if (!installPrompt) return;
    const prompt = installPrompt;
    installPrompt = null;
    button.hidden = true;
    await prompt.prompt();
    await prompt.userChoice;
  });
  window.addEventListener("appinstalled", function () {
    installPrompt = null;
    button.hidden = true;
  });
  standalone.addEventListener("change", function () {
    button.hidden = standalone.matches || !installPrompt;
  });
})();
