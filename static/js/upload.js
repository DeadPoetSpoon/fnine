(function () {
  "use strict";
  const input = document.getElementById("file-input");
  const form = input.form;
  const zone = input.closest("label");
  const submit = form.querySelector("[type=submit]");
  const label = submit.textContent;
  const name = document.getElementById("file-name");
  const remove = document.getElementById("remove-file");
  const error = document.getElementById("upload-error");
  const mib = 1024 * 1024;

  function select(files) {
    const file = files[0];
    let message = "";
    if (files.length > 1 || (file && (!/\.epub$/i.test(file.name) || !file.size))) message = error.dataset.invalid;
    else if (file?.size > 50 * mib) message = error.dataset.large;
    const valid = !!file && !message;
    if (!valid) input.value = "";
    else if (files !== input.files) input.files = files;
    error.textContent = message;
    zone.classList.toggle("has-file", valid);
    name.textContent = valid ? file.name + " · " + (file.size / mib).toFixed(2) + " MiB" : "";
    remove.hidden = !valid;
    submit.disabled = !valid;
  }

  select(input.files);
  input.addEventListener("change", function () { select(input.files); });
  remove.addEventListener("click", function () { select([]); input.focus(); });
  for (const type of ["dragover", "dragleave", "drop"]) {
    zone.addEventListener(type, function (event) {
      event.preventDefault();
      if (input.disabled) return;
      zone.classList.toggle("dragging", type === "dragover");
      if (type === "drop") select(event.dataTransfer.files);
    });
  }

  function setBusy(busy) {
    input.disabled = remove.disabled = submit.disabled = busy;
    submit.textContent = busy ? submit.dataset.busy : label;
    form.setAttribute("aria-busy", String(busy));
  }
  form.addEventListener("submit", async function (event) {
    event.preventDefault();
    if (submit.disabled || !input.files.length) return;
    const data = new FormData(form);
    setBusy(true);
    error.textContent = "";
    try {
      const response = await fetch(form.action, { method: "POST", body: data });
      if (response.ok && response.redirected) {
        location.assign(response.url);
        return;
      }
      error.textContent = response.status === 413 ? error.dataset.large
        : response.status === 400 ? error.dataset.invalid : error.dataset.failed;
    } catch (_) { error.textContent = error.dataset.failed; }
    setBusy(false);
  });
  window.addEventListener("pageshow", function (event) {
    if (event.persisted) { setBusy(false); select(input.files); }
  });
})();
