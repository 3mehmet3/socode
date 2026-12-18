// The password watcher: runs in an isolated world of
// every document of a page, apart from the page's own scripts, which can
// neither see nor call it. It reports through the world's binding:
//
//   {t:"focus", kind:"username"|"password", field, rect, top,
//    formPassword, autocomplete, url}    formPassword: the field's form
//                                         (or the formless fields) has a
//                                         password field, shown or not
//   {t:"blur", field}
//   {t:"submit", url, username, password} a form was sent with a password
//   {t:"username", url, username}         a user name was sent on its own
//   {t:"gone"}                            the sent form's password went away
//   {t:"forms", password}                 whether the document shows one
//   {t:"pick", field, index}              a real click picked row `index`
//                                         of the offer under `field`
//
// and fills saved logins on request: `__socodePasswords.fill(user, pw,
// field)`. `__socodePasswords.offer(field, labels)` shows SOCode's offer
// to fill under the focused field: a row per label (a saved login's user
// name over a masked password, or a line of text), painted on a canvas in
// a closed shadow root, so the page can read neither the labels (the
// user's email, the site's saved user names) nor the rows; an empty list
// takes it away. Fields are named by random tokens kept here, never
// written onto the page's nodes.
(function () {
  if (globalThis.__socodePasswords) return;
  // Without the binding (a world made later to fill) nothing is reported.
  var report = globalThis.__socodePasswordsReport;
  function send(message) {
    if (typeof report !== "function") return;
    try { report(JSON.stringify(message)); } catch (e) {}
  }
  var top = window === window.top;

  var tokens = new WeakMap();
  var fields = new Map();
  function token(el) {
    var t = tokens.get(el);
    if (!t) {
      t = "f" + Math.random().toString(36).slice(2) + Date.now().toString(36);
      tokens.set(el, t);
      fields.set(t, new WeakRef(el));
    }
    return t;
  }
  function byToken(t) {
    var ref = t && fields.get(t);
    var el = ref && ref.deref();
    return el && el.isConnected ? el : null;
  }

  var TEXTY = { "": 1, text: 1, email: 1, tel: 1, url: 1, search: 0 };
  var OTP = /one-time|otp|totp|2fa|mfa|verification|security.?code|sms|pin\b/i;
  var USERISH = /user|login|email|e-mail|account|identifier|phone|mail/i;
  // Fields that once were password fields (a "show password" toggle).
  var wasPassword = new WeakSet();

  function isInput(el) {
    return el && el.tagName === "INPUT";
  }
  function isPassword(el) {
    if (!isInput(el)) return false;
    var type = (el.getAttribute("type") || "").toLowerCase();
    if (type === "password") { wasPassword.add(el); return true; }
    return wasPassword.has(el) && type === "text";
  }
  function attrs(el) {
    return [el.name, el.id, el.getAttribute("autocomplete"), el.getAttribute("aria-label"),
      el.getAttribute("placeholder")].join(" ");
  }
  function isOtp(el) {
    return (el.getAttribute("autocomplete") || "") === "one-time-code" || OTP.test(attrs(el));
  }
  function isTexty(el) {
    if (!isInput(el) || isPassword(el)) return false;
    var type = (el.getAttribute("type") || "").toLowerCase();
    return TEXTY[type] === 1 && !isOtp(el);
  }
  function visible(el) {
    if (!el || !el.isConnected || el.disabled) return false;
    var rect = el.getBoundingClientRect();
    if (rect.width < 2 || rect.height < 2) return false;
    var style = getComputedStyle(el);
    return style.visibility !== "hidden" && style.display !== "none" && style.opacity !== "0";
  }
  // The inputs of a field's group: its form, or the document's inputs
  // outside any form. Open shadow roots are walked.
  function inputs(root) {
    var out = [];
    (function walk(node) {
      var list = node.querySelectorAll("input");
      for (var i = 0; i < list.length; i++) out.push(list[i]);
      var all = node.querySelectorAll("*");
      for (var j = 0; j < all.length && j < 3000; j++) {
        if (all[j].shadowRoot) walk(all[j].shadowRoot);
      }
    })(root);
    return out;
  }
  function groupOf(el) {
    var form = el.form || (el.closest && el.closest("form"));
    if (form) return { form: form, inputs: inputs(form) };
    return {
      form: null,
      inputs: inputs(document).filter(function (i) { return !i.form && !i.closest("form"); }),
    };
  }
  // A group's fields: its visible password fields, and the user name
  // field: the one that says so, else the last text field before the first
  // password field.
  function parse(group) {
    var passwords = group.inputs.filter(function (i) { return isPassword(i) && visible(i); });
    var texts = group.inputs.filter(function (i) { return isTexty(i) && visible(i); });
    var username = null;
    for (var i = 0; i < texts.length; i++) {
      var ac = (texts[i].getAttribute("autocomplete") || "").toLowerCase();
      if (ac.indexOf("username") >= 0 || ac === "email") { username = texts[i]; break; }
    }
    if (!username && passwords.length) {
      var first = passwords[0];
      for (var k = 0; k < texts.length; k++) {
        if (texts[k].compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING) {
          username = texts[k];
        }
      }
    }
    if (!username && !passwords.length) {
      for (var m = 0; m < texts.length; m++) {
        var t = texts[m];
        if ((t.getAttribute("type") || "") === "email" || USERISH.test(attrs(t))) { username = t; break; }
      }
    }
    return { passwords: passwords, username: username };
  }
  // The password a sent form signs in with: a new one when it sets one
  // (sign-up, change), else the first.
  function chosenPassword(passwords) {
    var filled = passwords.filter(function (p) { return p.value; });
    if (!filled.length) return null;
    for (var i = 0; i < filled.length; i++) {
      if ((filled[i].getAttribute("autocomplete") || "").indexOf("new-password") >= 0) return filled[i];
    }
    if (filled.length === 3) return filled[1];
    return filled[0];
  }

  // ---- Sending ----
  var watching = null;
  function capture(el) {
    var group = groupOf(el);
    var parsed = parse(group);
    var password = chosenPassword(parsed.passwords);
    var username = parsed.username ? parsed.username.value : "";
    if (!password) {
      if (username && !parsed.passwords.length) {
        send({ t: "username", url: location.href, username: username });
      }
      return;
    }
    send({ t: "submit", url: location.href, username: username, password: password.value });
    watchGone(password);
  }
  function watchGone(field) {
    if (watching) clearInterval(watching);
    var started = Date.now();
    watching = setInterval(function () {
      if (!visible(field)) {
        clearInterval(watching);
        watching = null;
        send({ t: "gone" });
      } else if (Date.now() - started > SAME_DOCUMENT_MS) {
        clearInterval(watching);
        watching = null;
      }
    }, 250);
  }
  var lastCapture = 0;
  function captureSoon(el) {
    // A click on the button and the form's submit come together.
    var now = Date.now();
    if (now - lastCapture < 50) return;
    lastCapture = now;
    capture(el);
  }
  addEventListener("submit", function (event) {
    var form = event.target;
    var input = form && form.querySelector && form.querySelector("input");
    if (input) captureSoon(input);
  }, true);
  addEventListener("click", function (event) {
    var target = event.target && event.target.closest &&
      event.target.closest("button, input[type=submit], input[type=button], [role=button]");
    if (!target) return;
    var group = groupOf(target);
    if (!parse(group).passwords.some(function (p) { return p.value; }) && !target.form) return;
    if (target.form && target.type === "submit") return; // The submit event follows.
    captureSoon(target);
  }, true);
  addEventListener("keydown", function (event) {
    if (event.key !== "Enter" || !isInput(event.target)) return;
    if (event.target.form) return; // The submit event follows.
    if (isPassword(event.target) || isTexty(event.target)) captureSoon(event.target);
  }, true);

  // ---- Focus ----
  function rectOf(el) {
    var r = el.getBoundingClientRect();
    return { x: r.left, y: r.top, width: r.width, height: r.height };
  }
  addEventListener("focusin", function (event) {
    var el = event.composedPath ? event.composedPath()[0] : event.target;
    if (!isInput(el)) return;
    var kind = isPassword(el) ? "password" : null;
    var group = null;
    if (!kind && isTexty(el)) {
      group = groupOf(el);
      if (parse(group).username === el) kind = "username";
    }
    if (!kind) return;
    // A two-step sign-in keeps its password field hidden: any counts.
    var formPassword = kind === "password" || group.inputs.some(isPassword);
    send({
      t: "focus", kind: kind, field: token(el), rect: rectOf(el), top: top,
      formPassword: formPassword,
      autocomplete: (el.getAttribute("autocomplete") || "").toLowerCase(),
      url: location.href,
    });
  }, true);
  addEventListener("focusout", function (event) {
    var el = event.composedPath ? event.composedPath()[0] : event.target;
    if (offered && offered.el === el) hideOffer();
    if (isInput(el) && tokens.has(el)) send({ t: "blur", field: tokens.get(el) });
  }, true);

  // ---- The offer under the focused field ----
  // Drawn as Chrome draws its own: a card under the field with an arrow
  // at it; a saved login's row shows its user name over a masked password
  // (and where it is kept, when not SOCode's), a text row one line.
  var LOGIN_ROW = 52, TEXT_ROW = 40, PAD = 6, ARROW = 8, ARROW_X = 40;
  var offered = null;
  function hideOffer() {
    if (!offered) return;
    var gone = offered;
    offered = null;
    removeEventListener("scroll", gone.place, true);
    removeEventListener("resize", gone.place, true);
    gone.el.removeEventListener("input", gone.typed, true);
    gone.host.remove();
  }
  function offer(field, labels) {
    hideOffer();
    var el = byToken(field);
    if (!el || !labels || !labels.length || !el.matches(":focus")) return false;
    // A label is a string (one line), or {text} (one line), or
    // {user, from} (a saved login).
    var rows = labels.map(function (label) {
      if (label && typeof label === "object" && label.text == null) {
        return { login: true, user: String(label.user || ""), from: label.from ? String(label.from) : "" };
      }
      return { login: false, text: String(label && label.text != null ? label.text : label) };
    });
    var tops = [], cardHeight = PAD;
    rows.forEach(function (row) {
      tops.push(cardHeight);
      cardHeight += row.login ? LOGIN_ROW : TEXT_ROW;
    });
    cardHeight += PAD;
    var dark = !!(window.matchMedia && matchMedia("(prefers-color-scheme: dark)").matches);
    var ink = dark ? "#e3e3e3" : "#1f1f1f";
    var soft = dark ? "#c4c7c5" : "#474747";
    var ratio = window.devicePixelRatio || 1;
    var width = Math.min(Math.max(el.getBoundingClientRect().width * 0.75, 260), 360);
    var height = cardHeight + ARROW;
    var host = document.createElement("div");
    host.style.cssText = "all: initial !important; position: fixed !important; " +
      "z-index: 2147483647 !important; width: " + width + "px !important; height: " +
      height + "px !important; display: block !important;";
    var root = host.attachShadow({ mode: "closed" });
    var canvas = document.createElement("canvas");
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    // The shadow follows the card and its arrow, not the canvas's box.
    canvas.style.cssText = "width: " + width + "px; height: " + height + "px; display: block; " +
      "cursor: pointer; filter: drop-shadow(0 1px 2px rgba(0,0,0," + (dark ? ".5" : ".22") +
      ")) drop-shadow(0 4px 12px rgba(0,0,0," + (dark ? ".45" : ".16") + "));";
    root.appendChild(canvas);
    var hover = -1;
    // Below the field the arrow points up from the card's top; above it,
    // down from its bottom.
    var below = true;
    function cardTop() { return below ? ARROW : 0; }
    function card(g) {
      var y = cardTop(), r = 8, w = width, h = cardHeight, x0 = ARROW_X;
      g.beginPath();
      g.moveTo(r, y);
      if (below) { g.lineTo(x0 - ARROW, y); g.lineTo(x0, y - ARROW); g.lineTo(x0 + ARROW, y); }
      g.lineTo(w - r, y);
      g.arcTo(w, y, w, y + r, r);
      g.lineTo(w, y + h - r);
      g.arcTo(w, y + h, w - r, y + h, r);
      if (!below) { g.lineTo(x0 + ARROW, y + h); g.lineTo(x0, y + h + ARROW); g.lineTo(x0 - ARROW, y + h); }
      g.lineTo(r, y + h);
      g.arcTo(0, y + h, 0, y + h - r, r);
      g.lineTo(0, y + r);
      g.arcTo(0, y, r, y, r);
      g.closePath();
    }
    // A globe, as Chrome shows for a site without its icon.
    function globe(g, cx, cy) {
      g.strokeStyle = soft;
      g.lineWidth = 1.4;
      g.beginPath();
      g.arc(cx, cy, 8, 0, Math.PI * 2);
      g.stroke();
      g.beginPath();
      g.ellipse(cx, cy, 3.4, 8, 0, 0, Math.PI * 2);
      g.moveTo(cx - 8, cy);
      g.lineTo(cx + 8, cy);
      g.stroke();
    }
    // A person, for the browser user's email.
    function person(g, cx, cy) {
      g.strokeStyle = soft;
      g.lineWidth = 1.4;
      g.beginPath();
      g.arc(cx, cy - 3, 3.5, 0, Math.PI * 2);
      g.stroke();
      g.beginPath();
      g.arc(cx, cy + 9, 7, Math.PI * 1.15, Math.PI * 1.85);
      g.stroke();
    }
    function fit(g, text, room) {
      while (text.length > 1 && g.measureText(text).width > room) text = text.slice(0, -2) + "\u2026";
      return text;
    }
    var FONT = "-apple-system, BlinkMacSystemFont, system-ui, sans-serif";
    function draw() {
      var g = canvas.getContext("2d");
      g.setTransform(ratio, 0, 0, ratio, 0, 0);
      g.clearRect(0, 0, width, height);
      g.fillStyle = dark ? "#292a2d" : "#ffffff";
      card(g);
      g.fill();
      g.save();
      card(g);
      g.clip();
      g.textBaseline = "middle";
      var room = width - 64;
      for (var i = 0; i < rows.length; i++) {
        var row = rows[i];
        var y = cardTop() + tops[i];
        var h = row.login ? LOGIN_ROW : TEXT_ROW;
        if (i === hover) {
          g.fillStyle = dark ? "rgba(255,255,255,.08)" : "rgba(31,31,31,.06)";
          g.fillRect(0, y, width, h);
        }
        if (row.login) {
          globe(g, 24, y + h / 2);
          g.fillStyle = row.user ? ink : soft;
          g.font = (row.user ? "600 " : "400 ") + "14px " + FONT;
          g.fillText(fit(g, row.user || "No username", room), 48, y + 17);
          g.fillStyle = soft;
          // Chrome's dots: larger than the text, spaced apart.
          g.font = "700 15px " + FONT;
          var dotsWidth = 0;
          for (var d = 0; d < 12; d++) {
            g.fillText("\u2022", 48 + d * 7, y + 36);
            dotsWidth = d * 7 + g.measureText("\u2022").width;
          }
          if (row.from) {
            var at = 48 + dotsWidth + 10;
            g.font = "400 12px " + FONT;
            g.fillText(fit(g, row.from, width - at - 12), at, y + 36);
          }
        } else {
          person(g, 24, y + h / 2);
          g.fillStyle = ink;
          g.font = "400 14px " + FONT;
          g.fillText(fit(g, row.text, room), 48, y + h / 2);
        }
      }
      g.restore();
    }
    function rowAt(event) {
      var r = canvas.getBoundingClientRect();
      var y = event.clientY - r.top - cardTop();
      for (var i = 0; i < rows.length; i++) {
        var h = rows[i].login ? LOGIN_ROW : TEXT_ROW;
        if (y >= tops[i] && y < tops[i] + h) return i;
      }
      return -1;
    }
    // A press keeps the field's focus; only a real click picks.
    canvas.addEventListener("mousedown", function (event) {
      event.preventDefault();
      event.stopPropagation();
    }, true);
    canvas.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      if (!event.isTrusted) return;
      var i = rowAt(event);
      if (i < 0) return;
      hideOffer();
      send({ t: "pick", field: field, index: i });
    }, true);
    canvas.addEventListener("mousemove", function (event) {
      var i = rowAt(event);
      if (i !== hover) { hover = i; draw(); }
    });
    canvas.addEventListener("mouseleave", function () { hover = -1; draw(); });
    function place() {
      if (!el.isConnected) return hideOffer();
      var r = el.getBoundingClientRect();
      var top = r.bottom + 2;
      var fits = top + height <= innerHeight || r.top - height - 2 < 0;
      if (!fits) top = r.top - height - 2;
      var left = Math.max(4, Math.min(r.left + 12, innerWidth - width - 4));
      host.style.setProperty("left", left + "px", "important");
      host.style.setProperty("top", top + "px", "important");
      if (fits !== below) { below = fits; draw(); }
    }
    // Typing a value of one's own: the offer steps aside.
    function typed(event) { if (event.isTrusted) hideOffer(); }
    offered = { el: el, host: host, place: place, typed: typed };
    draw();
    place();
    (document.body || document.documentElement).appendChild(host);
    addEventListener("scroll", place, true);
    addEventListener("resize", place, true);
    el.addEventListener("input", typed, true);
    return true;
  }
  addEventListener("keydown", function (event) {
    if (offered && event.key === "Escape") hideOffer();
  }, true);

  // ---- What the document shows ----
  function showsPassword() {
    var list = inputs(document);
    for (var i = 0; i < list.length; i++) if (isPassword(list[i]) && visible(list[i])) return true;
    return false;
  }
  if (top) {
    var told = null;
    var tell = function () {
      var now = showsPassword();
      if (now !== told) { told = now; send({ t: "forms", password: now }); }
    };
    var later = function () { setTimeout(tell, 0); setTimeout(tell, 1200); setTimeout(tell, 2400); };
    if (document.readyState === "loading") addEventListener("DOMContentLoaded", later, true);
    else later();
    addEventListener("load", function () { setTimeout(tell, 300); }, true);
  }

  // ---- Filling ----
  var setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  function put(el, value) {
    el.focus();
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }
  function fill(username, password, field, start) {
    var el = byToken(field) || start || document.activeElement;
    if (!isInput(el) || !(isPassword(el) || isTexty(el))) {
      el = inputs(document).filter(function (i) { return isPassword(i) && visible(i); })[0] || null;
    }
    if (!el) return { ok: false, why: "no password field" };
    var parsed = parse(groupOf(el));
    if (!parsed.passwords.length && !parsed.username) return { ok: false, why: "no login form" };
    var filled = { ok: true, username: false, password: false };
    if (parsed.username && username && !parsed.username.readOnly) {
      put(parsed.username, username);
      filled.username = true;
    }
    var target = parsed.passwords.filter(function (p) { return !p.readOnly; })[0];
    if (target && password) {
      put(target, password);
      filled.password = true;
    }
    if (!filled.username && !filled.password) return { ok: false, why: "the fields cannot be edited" };
    return filled;
  }

  var SAME_DOCUMENT_MS = 6000;
  globalThis.__socodePasswords = {
    fill: fill,
    offer: function (field, labels) {
      try { return offer(field, labels); } catch (e) { hideOffer(); return false; }
    },
  };
})();
