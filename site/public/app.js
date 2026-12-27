/* Keres marketing site interactions. No tracking, no third-party calls. */
(function () {
  "use strict";

  document.documentElement.classList.add("js");

  // Mobile nav.
  var menuBtn = document.getElementById("menuBtn");
  var navLinks = document.getElementById("navLinks");
  if (menuBtn && navLinks) {
    function closeMenu() {
      navLinks.classList.remove("open");
      menuBtn.setAttribute("aria-expanded", "false");
    }
    menuBtn.addEventListener("click", function (event) {
      event.stopPropagation();
      var open = navLinks.classList.toggle("open");
      menuBtn.setAttribute("aria-expanded", open ? "true" : "false");
    });
    navLinks.querySelectorAll("a").forEach(function (link) {
      link.addEventListener("click", closeMenu);
    });
    document.addEventListener("click", function (event) {
      if (!navLinks.classList.contains("open")) return;
      if (navLinks.contains(event.target) || menuBtn.contains(event.target)) return;
      closeMenu();
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape") closeMenu();
    });
    window.addEventListener("resize", function () {
      if (window.innerWidth > 900) closeMenu();
    });
  }

  // Reveal on scroll.
  var revealEls = document.querySelectorAll(".rv");
  if ("IntersectionObserver" in window && revealEls.length) {
    revealEls.forEach(function (el, index) {
      el.style.setProperty("--i", String(index % 3));
    });
    var io = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            entry.target.classList.add("in");
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.1, rootMargin: "0px 0px -30px 0px" },
    );
    revealEls.forEach(function (el) {
      io.observe(el);
    });
  } else {
    revealEls.forEach(function (el) {
      el.classList.add("in");
    });
  }

  // Build-it-for-you lead form.
  var card = document.getElementById("formCard");
  var form = document.getElementById("leadForm");
  var errorBox = document.getElementById("formError");
  var submitBtn = document.getElementById("submitBtn");
  var againBtn = document.getElementById("againBtn");
  if (!card || !form || !errorBox || !submitBtn) return;

  function field(name) {
    return form.querySelector('[data-f="' + name + '"]');
  }
  function setBad(name, bad) {
    var wrapper = field(name);
    if (wrapper) wrapper.classList.toggle("bad", bad);
  }
  function showError(message) {
    errorBox.textContent = message || "";
    errorBox.classList.toggle("show", Boolean(message));
  }
  function validate() {
    var task = form.elements.task.value.trim();
    var email = form.elements.email.value.trim();
    var emailOk = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email);
    setBad("task", task.length < 4);
    setBad("email", !emailOk);
    return task.length >= 4 && emailOk;
  }

  form.elements.task.addEventListener("input", function () {
    if (form.elements.task.value.trim().length >= 4) setBad("task", false);
  });
  form.elements.email.addEventListener("input", function () {
    if (/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(form.elements.email.value.trim())) {
      setBad("email", false);
    }
  });

  form.addEventListener("submit", function (event) {
    event.preventDefault();
    showError("");
    if (!validate()) {
      var firstBad = form.querySelector(".fld.bad .inp");
      if (firstBad) firstBad.focus();
      return;
    }
    var payload = {
      task: form.elements.task.value.trim(),
      site: form.elements.site.value.trim(),
      freq: (form.querySelector('input[name="freq"]:checked') || { value: "daily" }).value,
      email: form.elements.email.value.trim(),
      website: form.elements.website ? form.elements.website.value : "",
    };
    submitBtn.disabled = true;
    submitBtn.textContent = "Sending...";
    fetch("/api/build-request", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(payload),
    })
      .then(function (response) {
        return response
          .json()
          .catch(function () {
            return {};
          })
          .then(function (body) {
            if (!response.ok) {
              throw new Error((body && body.message) || "Could not send the request. Try again.");
            }
            return body;
          });
      })
      .then(function () {
        card.classList.add("sent");
      })
      .catch(function (cause) {
        showError(
          cause instanceof Error ? cause.message : "Could not send the request. Try again.",
        );
        submitBtn.disabled = false;
        submitBtn.textContent = "Send my request";
      });
  });

  if (againBtn) {
    againBtn.addEventListener("click", function () {
      form.reset();
      setBad("task", false);
      setBad("email", false);
      showError("");
      submitBtn.disabled = false;
      submitBtn.textContent = "Send my request";
      card.classList.remove("sent");
      form.elements.task.focus();
    });
  }
})();
