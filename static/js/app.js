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

  const button = document.getElementById("install-app");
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
  if ("serviceWorker" in navigator && window.isSecureContext) {
    navigator.serviceWorker.register("/sw.js").catch(function () {});
  }
})();
