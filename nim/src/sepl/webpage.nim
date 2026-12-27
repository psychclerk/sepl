## The page served by sepl --web: the same browser runtime the --js
## backend uses, plus a driver that makes it a thin client: every GUI
## command comes from the server over a WebSocket, and events, reads and
## dialogs are answered back to it.

import std/strutils
import sepl/jscss
import sepl/jsruntime
import sepl/jsruntime2
import sepl/jsruntime3
import sepl/jsglue

const WEB_DRIVER_JS* = r"""
(function () {
  const origClosewin = S.closewin;
  S.closewin = function(name) { __send({ t: "close", name: name }); };

  S.fire = function(widget, event) {
    __send({ t: "event", widget: widget, event: event });
  };

  const handlerStubs = {};
  function handlerFn(id) {
    if (!handlerStubs[id])
      handlerStubs[id] = async () => { __send({ t: "handler", id: id }); };
    return handlerStubs[id];
  }

  function doGui(m) {
    const kind = m.kind, a = m.a, b = m.b, c = m.c;
    const extras = m.extras || [];
    const handler = m.handler ? handlerFn(m.handler) : null;
    switch (kind) {
      case "window": S.window(a); return;
      case "winprop":
        S.winprop(a, b, extras[0] === undefined ? "" : extras[0],
                  extras[1] === undefined ? 0 : extras[1]);
        return;
      case "show": S.show(a); return;
      case "showmodal": S.showModal(a); return;
      case "doclose": origClosewin(a); return;
      case "center": S.center(a); return;
      case "autofit": S.autofit(a); return;
      case "winlayout": S.winlayout(a, b); return;
      case "removetab": S.removeTab(b, a); return;
      case "ctlprop":
        S.ctlprop(a, b, extras.length > 0 ? extras[0] : c);
        return;
      case "statusfield":
        S.statusfield(a, extras[0] === undefined ? "" : extras[0],
                      extras[1] === undefined ? 1 : extras[1]);
        return;
      case "font":
        S.font(a, b, extras[0] === undefined ? 0 : extras[0],
               !!extras[1], !!extras[2]);
        return;
      case "hide": S.hideControl(a); return;
      case "showctl": S.showControl(a); return;
      case "focus": S.focusControl(a); return;
      case "destroy": S.destroyControl(a); return;
      case "winstate": S.winState(a, b); return;
      case "timer": {
        if (b === "every") S.every(extras[0], a || "timer" + Math.random(),
                                   handler);
        else S.after(extras[0], handler);
        return;
      }
      case "stoptimer": S.stopTimer(a); return;
      default:
        S.gui(kind, a, b, c, handler, ...extras);
    }
  }

  function readValue(what, name, part) {
    switch (what) {
      case "text": return S.text_in(name);
      case "value": return S.value_in(name);
      case "selection": return S.selection_in(name);
      case "caret": return S.caret(name, part || "line");
      case "checked": {
        const mi = S.menuItems[name];
        return mi ? mi.__checked : false;
      }
      case "menulabel": return S.lastMenuLabel;
    }
    try { return S.read(what, name, part || null); }
    catch (e) { return null; }
  }

  async function doDialog(m) {
    const askText = (prompt) => {
      const raw = window.prompt(prompt, "");
      return raw === null ? { ok: false, text: "" } : { ok: true, text: raw };
    };
    const pickFileOpen = () => new Promise((res) => {
      const inp = document.createElement("input");
      inp.type = "file";
      inp.style.display = "none";
      document.body.appendChild(inp);
      let done = false;
      inp.addEventListener("change", async () => {
        done = true;
        const f = inp.files[0];
        if (!f) { res({ ok: false, text: "" }); inp.remove(); return; }
        let content = "";
        try { content = await f.text(); } catch (e) { content = ""; }
        res({ ok: true, text: f.name, content: content });
        inp.remove();
      });
      inp.addEventListener("cancel", () => {
        if (done) return;
        done = true;
        res({ ok: false, text: "" });
        inp.remove();
      });
      inp.click();
    });
    switch (m.kind) {
      case "input": {
        if (m.prompt === null || m.prompt === undefined) return { ok: false, text: "" };
        const r = askText(m.prompt);
        if (!r.ok) return r;
        if (m.itype === "number") {
          const n = parseFloat(r.text);
          if (isNaN(n)) return { ok: false, text: "" };
          return { ok: true, text: String(n) };
        }
        if (m.itype === "boolean")
          return { ok: true, text: String(r.text.trim().toLowerCase() === "true") };
        return r;
      }
      case "file": {
        if (m.save) {
          if (window.showSaveFilePicker) {
            try {
              const h = await window.showSaveFilePicker();
              return { ok: true, text: h.name };
            } catch (e) { return { ok: false, text: "" }; }
          }
          return askText("File to save (server path):");
        }
        const r = await pickFileOpen();
        if (r.ok) __send({ t: "upload", id: m.id, name: r.text,
                           content: r.content || "" });
        return r;
      }
      case "folder": {
        if (window.showDirectoryPicker) {
          try {
            const h = await window.showDirectoryPicker();
            return { ok: true, text: h.name };
          } catch (e) { return { ok: false, text: "" }; }
        }
        return askText("Folder (server path):");
      }
      case "color": {
        return new Promise((res) => {
          const inp = document.createElement("input");
          inp.type = "color";
          inp.style.display = "none";
          document.body.appendChild(inp);
          inp.addEventListener("change", () => {
            res({ ok: true, text: inp.value });
            inp.remove();
          });
          inp.click();
        });
      }
    }
    return { ok: false, text: "" };
  }

  const __ws = new WebSocket(
    (location.protocol === "https:" ? "wss://" : "ws://") +
    location.host + "/ws");
  let __wsOpen = false;
  const __queue = [];
  window.__send = function(obj) {
    if (__wsOpen) __ws.send(JSON.stringify(obj));
    else __queue.push(obj);
  };
  __ws.onopen = function() {
    __wsOpen = true;
    const q = __queue.splice(0);
    for (const o of q) __ws.send(JSON.stringify(o));
    __send({ t: "ready" });
  };
  __ws.onmessage = function(ev) {
    const m = JSON.parse(ev.data);
    Promise.resolve().then(async () => {
      switch (m.t) {
        case "gui": doGui(m); break;
        case "wire": S.wire(m.a, m.extras && m.extras[0]); break;
        case "hide": S.hideControl(m.a); break;
        case "showctl": S.showControl(m.a); break;
        case "focus": S.focusControl(m.a); break;
        case "destroy": S.destroyControl(m.a); break;
        case "stoptimer": S.stopTimer(m.a); break;
        case "show": S.show(m.a); break;
        case "showmodal": S.showModal(m.a); break;
        case "doclose": origClosewin(m.a); break;
        case "center": S.center(m.a); break;
        case "autofit": S.autofit(m.a); break;
        case "statusfield":
          S.statusfield(m.a, m.extras && m.extras[0] || "",
                        m.extras && m.extras[1] || 1);
          break;
        case "read": {
          const v = readValue(m.what, m.name, m.part);
          __send({ t: "readr", id: m.id, value: v === undefined ? null : v });
          break;
        }
        case "dialog": {
          const r = await doDialog(m);
          __send({ t: "dialogr", id: m.id, ok: r.ok, text: r.text });
          break;
        }
        case "msgbox": {
          await S.msgbox(m.text, m.kind);
          __send({ t: "msgboxr", id: m.id });
          break;
        }
      }
    }).catch(e => console.error(e));
  };
  __ws.onclose = function() {
    document.body.style.opacity = "0.6";
  };
})();
"""

const WEB_PAGE_TMPL* = r"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>SEPL</title>
<style>@@CSS@@</style>
</head>
<body>
<div id="sepl-desktop"></div>
<script>
@@RUNTIME@@
</script>
</body>
</html>
"""

proc buildWebPage*(): string =
  ## the full thin-client page: browser runtime + glue + WebSocket driver
  let runtime = RUNTIME_JS & RUNTIME_JS2 & RUNTIME_JS3 & RUNTIME_JS_GLUE &
    "\nvar SEPL = S;\n" & WEB_DRIVER_JS
  result = WEB_PAGE_TMPL
    .replace("@@CSS@@", RUNTIME_CSS)
    .replace("@@RUNTIME@@", runtime.replace("</script", "<\\/script"))
