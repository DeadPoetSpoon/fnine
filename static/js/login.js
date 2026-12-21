(function () {
  "use strict";
  const form = document.querySelector(".login-form");
  const pinField = document.getElementById("member-pin-field");
  const pin = form?.elements.pin;
  if (!form || !pinField || !pin) return;
  function updatePin() {
    const selected = form.querySelector("input[name=member_id]:checked");
    const required = selected?.dataset.requiresPin === "true";
    pinField.hidden = !required;
    pin.required = required;
    if (!required) pin.value = "";
  }
  form.querySelectorAll("input[name=member_id]").forEach(function (input) {
    input.addEventListener("change", updatePin);
  });
  updatePin();
})();
