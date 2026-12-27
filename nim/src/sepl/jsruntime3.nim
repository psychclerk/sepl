## SEPL.js runtime part 3: properties, editor, dialogs, timers,
## virtual file system, databases, stdlib, event loop.

const RUNTIME_JS3* = r"""
Object.assign(S, {
  // ---------- properties ----------
  ctlprop(control, prop, value) {
    const el = S.controls[control];
    if (!el) throw new SeplError("Control '" + control + "' not found");
    const kind = S.kinds[control];
    switch (prop) {
      case "text": case "caption": case "label": {
        if (kind === "button" || kind === "label" || kind === "heading")
          el.textContent = S.text(value);
        else if (kind === "textbox" || kind === "textarea" ||
                 kind === "codeeditor")
          el.value = S.text(value);
        else if (kind === "dropdown" || kind === "list") {
          const v = S.text(value);
          for (const opt of el.options)
            if (opt.value === v) { el.value = v; break; }
        }
        else if (kind === "menu") {
          const t = el.firstChild;
          if (t) t.textContent = S.text(value).replace(/&(.)/, "$1");
        }
        else if (kind === "statusbar") {
          if (el.children[0]) el.children[0].textContent = S.text(value);
        }
        else if (el.__labelSpan) el.__labelSpan.textContent = S.text(value);
        else el.textContent = S.text(value);
        break;
      }
      case "items": {
        const items = S.iter(value).map(x => S.text(x));
        if (kind === "dropdown" || kind === "list") {
          el.innerHTML = "";
          for (const it of items) el.add(new Option(it, it));
        } else if (kind === "listview") {
          el.querySelector("tbody").innerHTML = "";
          el.__rows = [];
          for (const row of items) S.listRow(control, [row]);
        }
        break;
      }
      case "value": {
        if (kind === "checkbox") el.checked = S.truth(value);
        else if (kind === "three state checkbox") {
          if (S.text(value) === "unknown") {
            el.indeterminate = true; el.checked = false;
          } else {
            el.indeterminate = false; el.checked = S.truth(value);
          }
        }
        else if (kind === "radiobutton") el.checked = S.truth(value);
        else if (kind === "date picker" || kind === "time picker" ||
                 kind === "color picker" || kind === "font picker")
          el.value = S.text(value);
        else if (kind === "slider" || kind === "spinner" || kind === "progressbar")
          el.value = S.toNum(value);
        else if (kind === "dropdown") {
          const v = S.text(value);
          if ([...el.options].some(o => o.value === v)) el.value = v;
          else el.selectedIndex = S.toNum(value) - 1;
        }
        else if (kind === "list") {
          const v = S.text(value);
          for (const opt of el.options)
            if (opt.value === v) { el.value = v; break; }
        }
        else if (kind === "listview") {
          const row = S.toNum(value) - 1;
          if (row < 0 || row >= el.__rows.length)
            throw new SeplError("Row " + (row + 1) + " does not exist in '" +
                                control + "'");
          S.selectLvRow(control, el.__rows[row]);
        }
        else if (kind === "tab" ||
                 (kind === "layout" && el.classList.contains("sepl-layout-tab"))) {
          const pages = [...el.querySelectorAll(".sepl-tabpage")];
          const idx = S.toNum(value) - 1;
          if (idx < 0 || idx >= pages.length)
            throw new SeplError("No tab page " + value);
          const tabs = [...el.querySelectorAll(".sepl-tab")];
          S.selectTab(el, tabs[idx], pages[idx]);
        }
        else if (kind === "date picker") el.value = S.text(value);
        else if (kind === "color picker") el.value = S.text(value);
        else if (kind === "font picker") el.value = S.text(value);
        else if (S.menuItems[control]) S.checkMenuItem(S.menuItems[control], S.truth(value));
        else throw new SeplError("Cannot set a value on '" + control + "'");
        break;
      }
      case "checked": {
        if (S.menuItems[control]) S.checkMenuItem(S.menuItems[control], S.truth(value));
        else if (kind === "checkbox" || kind === "radiobutton") {
          el.checked = S.truth(value);
          if (kind === "three state checkbox") el.indeterminate = false;
        } else if (kind === "three state checkbox") {
          el.indeterminate = false;
          el.checked = S.truth(value);
        }
        break;
      }
      case "enabled": {
        const v = (typeof value === "boolean") ? value :
          (value === true || value === 1 || S.text(value) === "true");
        el.disabled = !v;
        el.classList.toggle("disabled", !v);
        break;
      }
      case "editable": {
        const v = (typeof value === "boolean") ? value :
          (value === true || value === 1 || S.text(value) === "true");
        el.readOnly = !v;
        el.style.background = el.readOnly ? "#eee" : "";
        break;
      }
      case "tooltip": el.title = S.text(value); break;
      case "title": {
        if (kind === "tabpage") {
          const nb = el.closest(".sepl-layout-tab");
          const pages = [...nb.querySelectorAll(".sepl-tabpage")];
          const idx = pages.indexOf(el);
          if (idx >= 0)
            nb.querySelectorAll(".sepl-tab")[idx].textContent = S.text(value);
        } else if (kind === "layout" && el.classList.contains("sepl-layout-tab")) {
          const pages = [...el.querySelectorAll(".sepl-tabpage")];
          const active = el.querySelector(".sepl-tabpage.active");
          const idx = Math.max(0, pages.indexOf(active));
          const tabs = el.querySelectorAll(".sepl-tab");
          if (tabs[idx]) tabs[idx].textContent = S.text(value);
        }
        break;
      }
      case "width": {
        el.style.width = S.toNum(value) + "px";
        const p = el.parentElement;
        if (p && p.classList.contains("sepl-layout-h")) el.style.flexGrow = "0";
        break;
      }
      case "height": {
        el.style.height = S.toNum(value) + "px";
        const p = el.parentElement;
        if (p && (p.classList.contains("sepl-layout-v") ||
                  p.classList.contains("sepl-content"))) el.style.flexGrow = "0";
        break;
      }
      case "theme": {
        if (kind === "codeeditor") {
          el.__seplTheme = S.text(value);
          if (el.__monaco) {
            const t = el.__seplTheme;
            monaco.editor.setTheme(S.monacoThemes[t] ? t : "vs");
          } else S.applyTheme(el, el.__seplTheme);
        }
        break;
      }
      case "language": {
        if (kind === "codeeditor") {
          el.__seplLanguage = S.text(value);
          if (el.__monaco && el.__model)
            monaco.editor.setModelLanguage(el.__model,
              S.monacoLang(el.__seplLanguage));
        }
        break;
      }
      case "image": el.src = S.text(value); break;
      case "gridlines": el.classList.toggle("gridlines", S.truth(value)); break;
      default:
        throw new SeplError("Unknown control property '" + prop + "'");
    }
  },
  checkMenuItem(item, on) {
    item.__checked = on;
    item.querySelector(".sepl-check").textContent =
      on ? "\u2713" : (item.__radio ? "\u2022" : "");
  },
  applyTheme(el, theme) {
    const themes = {
      light: ["#ffffff", "#000000"], dark: ["#2e2e2e", "#f0f0f0"],
      monokai: ["#272822", "#f8f8f2"], qbasic: ["#0000a8", "#ffff55"],
    };
    const t = themes[theme] || themes.light;
    el.style.background = t[0];
    el.style.color = t[1];
  },
  font(control, fontName, size, bold, italic) {
    const el = S.controls[control];
    if (!el) throw new SeplError("Control '" + control + "' not found");
    if (el.__monaco) {
      el.__monaco.updateOptions({
        fontFamily: fontName,
        fontSize: S.toNum(size) > 0 ? S.toNum(size) : 13,
        fontWeight: bold ? "700" : "400",
      });
      return;
    }
    el.style.fontFamily = fontName;
    if (S.toNum(size) > 0) el.style.fontSize = S.toNum(size) + "px";
    el.style.fontWeight = bold ? "700" : "400";
    el.style.fontStyle = italic ? "italic" : "normal";
  },
  colour(control, ckind, value) {
    const el = S.controls[control];
    if (!el) throw new SeplError("Control '" + control + "' not found");
    const c = S.cssColor(S.text(value));
    if (ckind === "background") el.style.background = c;
    else el.style.color = c;
  },
  hideControl(name) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    if (S.kinds[name] === "window") { el.classList.remove("visible"); return; }
    el.classList.add("hidden");
  },
  showControl(name) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    if (S.kinds[name] === "window") { el.classList.add("visible"); return; }
    el.classList.remove("hidden");
  },
  focusControl(name) {
    const el = S.controls[name];
    if (el && el.focus) el.focus();
  },
  destroyControl(name) {
    const el = S.controls[name];
    if (el) el.remove();
    delete S.controls[name];
  },

  // ---------- editor ----------
  editop(name, op) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    if (el.__monaco) {
      switch (op) {
        case "undo": el.__monaco.trigger("sepl", "undo"); break;
        case "redo": el.__monaco.trigger("sepl", "redo"); break;
        case "cut":
          if (navigator.clipboard)
            navigator.clipboard.writeText(el.__model.getValueInRange(el.__monaco.getSelection()));
          el.__monaco.trigger("sepl", "deleteLeft");
          break;
        case "copy":
          if (navigator.clipboard)
            navigator.clipboard.writeText(el.__model.getValueInRange(el.__monaco.getSelection()));
          break;
        case "paste":
          if (navigator.clipboard)
            navigator.clipboard.readText().then(t => {
              const sel = el.__monaco.getSelection();
              el.__monaco.executeEdits("sepl", [{ range: sel, text: t }]);
            });
          break;
        case "selectall":
          el.__monaco.setSelection(el.__model.getFullModelRange());
          break;
      }
      return;
    }
    switch (op) {
      case "undo": document.execCommand("undo"); break;
      case "redo": document.execCommand("redo"); break;
      case "cut":
        el.select();
        document.execCommand("cut");
        break;
      case "copy":
        el.select();
        document.execCommand("copy");
        break;
      case "paste":
        if (navigator.clipboard) {
          navigator.clipboard.readText().then(t => {
            const start = el.selectionStart || 0, end = el.selectionEnd || 0;
            el.value = el.value.slice(0, start) + t + el.value.slice(end);
          });
        }
        break;
      case "selectall": el.select(); break;
    }
  },
  selrange(name, a, b) {
    const el = S.controls[name];
    if (!el || el.setSelectionRange === undefined)
      throw new SeplError("Control '" + name + "' does not support selection");
    el.focus();
    el.setSelectionRange(S.toNum(a), S.toNum(b));
  },
  gotoline(name, lineNo) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    const lines = el.value.split("\n");
    let pos = 0;
    for (let i = 0; i < Math.min(lineNo - 1, lines.length); i++)
      pos += lines[i].length + 1;
    el.focus();
    el.setSelectionRange(pos, pos);
  },
  caret(name, part) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    const upto = el.value.slice(0, el.selectionStart || 0);
    const lines = upto.split("\n");
    return part === "line" ? String(lines.length)
                           : String(lines[lines.length - 1].length + 1);
  },

  // ---------- dialogs ----------
  msgbox(text, kind) {
    S.ensureConsole();
    const ov = document.createElement("div");
    ov.className = "sepl-overlay visible";
    ov.innerHTML = '<div class="sepl-dialog"><div class="dlg-msg"></div>' +
      '<div class="dlg-buttons"><button>OK</button></div></div>';
    ov.querySelector(".dlg-msg").textContent = text;
    if (kind === "warning") ov.querySelector(".dlg-msg").style.color = "#a05a00";
    if (kind === "error") ov.querySelector(".dlg-msg").style.color = "#b91c1c";
    document.body.appendChild(ov);
    return new Promise(res => {
      ov.querySelector("button").onclick = () => {
        ov.remove();
        res("ok");
      };
    });
  },
  confirmBox(text) {
    return window.confirm(S.text(text)) ? "ok" : "cancel";
  },
  inputBox(text, ttype) {
    const raw = window.prompt(S.text(text), "");
    if (raw === null) return "";
    if (ttype === "number") {
      const n = parseFloat(raw);
      if (isNaN(n)) throw new SeplError("Please enter a number");
      return n;
    }
    if (ttype === "boolean") return raw.trim().toLowerCase() === "true";
    return raw;
  },
  async fileDialog(kind) {
    if (kind === "open") return window.prompt("File to open:", "data.txt") || "";
    return window.prompt("File to save:", "data.txt") || "";
  },
  async showDialog(name) {
    const w = S.windows[name];
    if (!w) throw new SeplError("Window '" + name + "' not found");
    let ov = document.querySelector(".sepl-overlay.visible");
    if (!ov) {
      ov = document.createElement("div");
      ov.className = "sepl-overlay visible";
      document.body.appendChild(ov);
      ov.appendChild(w);
      w.classList.add("visible");
    }
    S.openDialog = name;
    return new Promise(res => { S.dialogResolve = res; });
  },

  // ---------- timers ----------
  after(ms, fn) { setTimeout(() => await0(fn), S.toNum(ms)); },
  every(ms, name, fn) {
    S.stopTimer(name);
    S.timers[name] = setInterval(() => await0(fn), S.toNum(ms));
  },
  stopTimer(name) {
    if (S.timers[name]) {
      clearInterval(S.timers[name]);
      delete S.timers[name];
    }
  },

  // ---------- virtual file system (localStorage-backed) ----------
  fsKey: "seplfs",
  loadFs() {
    try { S.fs = JSON.parse(localStorage.getItem(S.fsKey) || "{}"); }
    catch (e) { S.fs = {}; }
  },
  saveFs() {
    try { localStorage.setItem(S.fsKey, JSON.stringify(S.fs)); } catch (e) {}
  },
  async fwrite(path, value, append) {
    const p = S.text(path);
    if (append && S.fs[p]) S.fs[p].data += S.text(value);
    else S.fs[p] = { data: S.text(value), dir: false };
    S.saveFs();
  },
  async fread(path) {
    const p = S.text(path);
    if (!S.fs[p]) throw new SeplError("File '" + p + "' not found");
    if (S.fs[p].dir) throw new SeplError("'" + p + "' is a folder");
    return S.fs[p].data;
  },
  fexists(path) {
    const f = S.fs[S.text(path)];
    return !!f && !f.dir;
  },
  fdelete(path) { delete S.fs[S.text(path)]; S.saveFs(); },
  mkdir(path) {
    const p = S.text(path);
    if (!S.fs[p]) S.fs[p] = { data: "", dir: true };
    S.saveFs();
  },
  rmdir(path) { delete S.fs[S.text(path)]; S.saveFs(); },
  async fcopy(src, dst) {
    const s = S.text(src), d = S.text(dst);
    if (!S.fs[s]) throw new SeplError("File '" + s + "' not found");
    S.fs[d] = { data: S.fs[s].data, dir: S.fs[s].dir };
    S.saveFs();
  },
  async fmove(src, dst) {
    await S.fcopy(src, dst);
    S.fdelete(src);
  },
  chdir(path) { S.cwd = S.text(path); },
  fileSize(path) {
    const f = S.fs[S.text(path)];
    return f ? f.data.length : 0;
  },
  isFile(path) { return S.fexists(path); },
  isDirectory(path) { const f = S.fs[S.text(path)]; return !!f && f.dir; },
  listDirectory() { return Object.keys(S.fs); },
  currentDirectory() { return S.cwd; },
  osName() {
    const ua = navigator.userAgent;
    if (/Win/.test(ua)) return "windows";
    if (/Mac/.test(ua)) return "mac";
    return "linux";
  },
  homeDir() { return "/home/sepl"; },
  tempDir() { return "/tmp"; },
  pathJoin(a, b) { return S.text(a) + "/" + S.text(b); },
  baseName(p) {
    const parts = S.text(p).split("/");
    return parts[parts.length - 1];
  },
  getEnvironment(name) { return ""; },
  commandArgs() { return []; },
  runProgram(cmd, args) {
    S.say("runProgram is not available in the browser (tried: " + cmd + ")");
    return 1;
  },

  // ---------- databases (localStorage-backed) ----------
  dbopen(path) {
    const p = S.text(path);
    const key = "sepldb:" + p;
    let data = null;
    try { data = JSON.parse(localStorage.getItem(key) || "null"); }
    catch (e) { data = null; }
    const db = { path: p, tables: data || {}, key };
    S.dbSave(db);
    return db;
  },
  dbSave(db) {
    try { localStorage.setItem(db.key, JSON.stringify(db.tables)); }
    catch (e) {}
  },
  dbclose(db) {
    S.dbSave(db);
  },
  dbcreate(db, tname, cols) {
    db.tables[tname] = {
      columns: cols.map(c => ({ name: c[0], type: c[1], primary: !!c[2] })),
      rows: [],
    };
    S.dbSave(db);
  },
  dbinsert(db, tname, fields) {
    const table = db.tables[tname];
    if (!table) throw new SeplError("No table called '" + tname + "'");
    const row = {};
    for (const [k, v] of fields) row[k] = v;
    table.rows.push(row);
    S.dbSave(db);
  },
  record(row) {
    const m = new Map();
    for (const k in row) m.set(k, row[k]);
    m.count = m.size;
    m.isEmpty = m.size === 0;
    return m;
  },
  dbfind(db, tname, cond) {
    const table = db.tables[tname];
    if (!table) throw new SeplError("No table called '" + tname + "'");
    let rows = table.rows;
    if (cond !== null && cond !== undefined)
      rows = rows.filter(r => S.truth(S.evalCond(cond, r)));
    return rows.map(r => S.record(r));
  },
  evalCond(cond, row) {
    if (cond && cond.__fn) return cond.__fn(row);
    return cond;
  },
  dbquery(db, sql, params) {
    const text = S.text(sql).trim();
    const sel = text.match(
      /^SELECT\s+(.+?)\s+FROM\s+(\w+)(?:\s+WHERE\s+(.+))?$/i);
    if (!sel)
      throw new SeplError("The browser backend supports SELECT queries " +
        "only (got: " + text.slice(0, 40) + "...)");
    const table = db.tables[sel[2]];
    if (!table) throw new SeplError("No table called '" + sel[2] + "'");
    let rows = table.rows.slice();
    if (sel[3]) {
      let pi = 0;
      const cond = sel[3].replace(/\?/g, () => {
        const v = params[pi];
        pi++;
        return (typeof v === "string") ? JSON.stringify(v) : String(v);
      });
      rows = rows.filter(r => S.sqlCond(cond, r));
    }
    const colPart = sel[1].trim();
    let cols = null;
    if (colPart !== "*") cols = colPart.split(",").map(c => c.trim());
    const out = rows.map(r => {
      const m = S.record(r);
      if (cols) {
        const f = new Map();
        for (const c of cols) if (m.has(c)) f.set(c, m.get(c));
        f.count = f.size;
        f.isEmpty = f.size === 0;
        return f;
      }
      return m;
    });
    S.globals["queryResult"] = out;
    return out;
  },
  sqlCond(cond, row) {
    const m = new Map(Object.entries(row));
    const val = (token) => {
      const t = token.trim();
      if (/^".*"$/.test(t)) return t.slice(1, -1);
      if (/^-?\d+(\.\d+)?$/.test(t)) return parseFloat(t);
      if (m.has(t)) return m.get(t);
      return t;
    };
    const cmp = cond.match(
      /(\w+)\s*(==|=|!=|>=|<=|>|<)\s*(.+?)(?:\s+AND\s+(.+))?$/i);
    if (!cmp) return true;
    const a = val(cmp[1]);
    const op = cmp[2] === "=" ? "==" : cmp[2];
    const b = val(cmp[3]);
    let res;
    if (op === "==") res = S.eq(a, b);
    else if (op === "!=") res = !S.eq(a, b);
    else {
      const na = S.toNum(a), nb = S.toNum(b);
      const nc = na < nb ? -1 : na > nb ? 1 : 0;
      res = op === ">" ? nc > 0 : op === "<" ? nc < 0
          : op === ">=" ? nc >= 0 : nc <= 0;
    }
    if (res && cmp[4]) return S.sqlCond(cmp[4], row);
    return res;
  },
  dbupdate(db, tname, sets, cond, all) {
    const table = db.tables[tname];
    if (!table) throw new SeplError("No table called '" + tname + "'");
    for (const row of table.rows) {
      if (all || (cond !== null && cond !== undefined &&
                  S.truth(S.evalCond(cond, row)))) {
        for (const [k, v] of sets)
          row[k] = (v && v.__fn) ? v.__fn(row) : v;
      }
    }
    S.dbSave(db);
  },
  dbdelete(db, tname, cond) {
    const table = db.tables[tname];
    if (!table) throw new SeplError("No table called '" + tname + "'");
    if (cond === null) table.rows = [];
    else table.rows = table.rows.filter(
      r => !S.truth(S.evalCond(cond, r)));
    S.dbSave(db);
  },
  dbaddcol(db, tname, col) {
    const table = db.tables[tname];
    if (!table) throw new SeplError("No table called '" + tname + "'");
    table.columns.push({ name: col[0], type: col[1], primary: !!col[2] });
    S.dbSave(db);
  },

  // ---------- modules ----------
  modules: {
    math: {
      sqrt: Math.sqrt, floor: Math.floor, ceil: Math.ceil,
      pow: Math.pow, fabs: Math.abs, abs: Math.abs,
      sin: Math.sin, cos: Math.cos, tan: Math.tan,
      log: Math.log, exp: Math.exp, pi: Math.PI, e: Math.E,
      factorial: (n) => {
        let r = 1;
        for (let i = 2; i <= n; i++) r *= i;
        return r;
      },
      gcd: (a, b) => {
        a = Math.abs(Math.trunc(a));
        b = Math.abs(Math.trunc(b));
        while (b) { const t = b; b = a % b; a = t; }
        return a;
      },
    },
    random: {
      randint: (a, b) => a + Math.floor(Math.random() * (b - a + 1)),
      random: () => Math.random(),
      choice: (arr) => arr[Math.floor(Math.random() * arr.length)],
      randomDecimal: () => Math.random(),
    },
    time: { time: () => Date.now() / 1000 },
    datetime: {
      now: () => ({
        isoformat: () => new Date().toISOString(),
        year: new Date().getFullYear(),
        month: new Date().getMonth() + 1,
        day: new Date().getDate(),
      }),
      date: () => new Date().toISOString().slice(0, 10),
    },
    string: {
      capwords: (s) => S.text(s).replace(/\w\S*/g,
        w => w[0].toUpperCase() + w.slice(1).toLowerCase()),
    },
    os: {
      getcwd: () => S.currentDirectory(),
      name: () => S.osName(),
      sep: "/",
      path: { join: (a, b) => S.pathJoin(a, b) },
    },
  },
  module(name) {
    if (!S.modules[name])
      throw new SeplError("The browser backend supports the modules math, " +
        "random, time, datetime, string and os (not '" + name + "')");
    return S.modules[name];
  },
  moduleStar(name) {
    const m = S.module(name);
    const out = {};
    for (const k in m) out[k] = m[k];
    return out;
  },
  moduleMember(name, member) {
    const m = S.module(name);
    if (typeof m[member] !== "undefined") return m[member];
    if (member === name) return m;
    throw new SeplError("Module '" + name + "' has no attribute '" +
      member + "'");
  },
  modcall(mod, name, args) {
    const m = S.modules[mod];
    if (!m) throw new SeplError("Unknown module '" + mod + "'");
    if (typeof m[name] !== "function")
      throw new SeplError("Module '" + mod + "' has no function '" + name + "'");
    return m[name](...args);
  },
});

// ---------- stdlib function dispatcher ----------
Object.assign(S, {
  fn(name, args) {
    let a = args;
    if (a.length > 0 && a[a.length - 1] && a[a.length - 1].__kw)
      a = a.slice(0, -1);
    switch (name) {
      case "length": case "count": return S.countOf(a[0]);
      case "uppercase": return S.text(a[0]).toUpperCase();
      case "lowercase": return S.text(a[0]).toLowerCase();
      case "trim": return S.text(a[0]).trim();
      case "split": return S.text(a[0]).split(S.text(a[1]));
      case "join": return a[0].map(x => S.text(x)).join(S.text(a[1]));
      case "replace": return S.text(a[0]).split(S.text(a[1])).join(S.text(a[2]));
      case "contains": return S.text(a[0]).includes(S.text(a[1]));
      case "startsWith": return S.text(a[0]).startsWith(S.text(a[1]));
      case "endsWith": return S.text(a[0]).endsWith(S.text(a[1]));
      case "position": {
        const from = a.length > 2 ? Math.max(0, S.toNum(a[2]) - 1) : 0;
        return S.text(a[0]).indexOf(S.text(a[1]), from) + 1;
      }
      case "substring": {
        const s = S.text(a[0]);
        const start = Math.max(0, S.toNum(a[1]) - 1);
        const count = a.length > 2 ? S.toNum(a[2]) : s.length - start;
        return s.substr(start, count);
      }
      case "reverseText": return S.text(a[0]).split("").reverse().join("");
      case "repeated": {
        const n = S.toNum(a[1]);
        return n <= 0 ? "" : S.text(a[0]).repeat(n);
      }
      case "leftOf": {
        const i = S.text(a[0]).indexOf(S.text(a[1]));
        return i < 0 ? "" : S.text(a[0]).slice(0, i);
      }
      case "rightOf": {
        const i = S.text(a[0]).indexOf(S.text(a[1]));
        return i < 0 ? "" : S.text(a[0]).slice(i + S.text(a[1]).length);
      }
      case "padLeft": return S.text(a[0]).padStart(S.toNum(a[1]), a.length > 2 ? S.text(a[2]) : " ");
      case "padRight": return S.text(a[0]).padEnd(S.toNum(a[1]), a.length > 2 ? S.text(a[2]) : " ");
      case "countOf": {
        let n = 0, i = 0;
        const hay = S.text(a[0]), needle = S.text(a[1]);
        while ((i = hay.indexOf(needle, i)) >= 0) { n++; i += needle.length; }
        return n;
      }
      case "chars": return S.text(a[0]).split("");
      case "charCode": return S.text(a[0]).charCodeAt(0);
      case "character": return String.fromCharCode(S.toNum(a[0]));
      case "titleCase":
        return S.text(a[0]).split(/\s+/).filter(w => w !== "")
          .map(w => w[0].toUpperCase() + w.slice(1).toLowerCase()).join(" ");
      case "lines": return S.text(a[0]).split("\n");
      case "newline": return "\n";
      case "newlineJoin": return a[0].map(x => S.text(x)).join("\n");
      case "lineAt": {
        const upto = S.text(a[0]).slice(0, S.toNum(a[1]));
        return upto.split("\n").length;
      }
      case "first": return S.first(a[0]);
      case "last": return S.last(a[0]);
      case "indexOf": {
        if (Array.isArray(a[0])) {
          for (let i = 0; i < a[0].length; i++)
            if (S.eq(a[0][i], a[1])) return i + 1;
          return 0;
        }
        return S.text(a[0]).indexOf(S.text(a[1])) + 1;
      }
      case "sorted": return [...S.iter(a[0])].sort(S.cmpFn);
      case "reversed": return [...S.iter(a[0])].reverse();
      case "sum": return a[0].reduce((x, y) => x + S.toNum(y), 0);
      case "average": {
        if (!a[0].length)
          throw new SeplError("average() of an empty list");
        return a[0].reduce((x, y) => x + S.toNum(y), 0) / a[0].length;
      }
      case "minimum": return Math.min(S.toNum(a[0]), S.toNum(a[1]));
      case "maximum": return Math.max(S.toNum(a[0]), S.toNum(a[1]));
      case "minimumOf": return Math.min(...a[0].map(S.toNum));
      case "maximumOf": return Math.max(...a[0].map(S.toNum));
      case "absolute": return Math.abs(S.toNum(a[0]));
      case "round": {
        const x = S.toNum(a[0]);
        const f = Math.floor(x);
        if (x - f === 0.5) return (f % 2 === 0) ? f : f + 1;
        return Math.round(x);
      }
      case "floor": return Math.floor(S.toNum(a[0]));
      case "ceiling": return Math.ceil(S.toNum(a[0]));
      case "truncate": return Math.trunc(S.toNum(a[0]));
      case "clamp":
        return Math.max(S.toNum(a[1]), Math.min(S.toNum(a[2]), S.toNum(a[0])));
      case "squareRoot": {
        const x = S.toNum(a[0]);
        if (x < 0) throw new SeplError("squareRoot of a negative number");
        return Math.sqrt(x);
      }
      case "integer": case "tointeger": return Math.trunc(S.toNum(a[0]));
      case "float": case "tofloat": return S.toNum(a[0]);
      case "tostring": return S.text(a[0]);
      case "typeOf": {
        const v = a[0];
        if (v === null || v === undefined) return "nothing";
        if (typeof v === "boolean") return "boolean";
        if (typeof v === "number") return "number";
        if (typeof v === "string") return "text";
        if (Array.isArray(v)) return "list";
        if (v instanceof Map) return "dictionary";
        return "object";
      }
      case "isNumber":
        return typeof a[0] === "number" && isFinite(a[0]);
      case "isText": return typeof a[0] === "string";
      case "isList": return Array.isArray(a[0]);
      case "isDictionary": return a[0] instanceof Map;
      case "isNothing": return a[0] === null || a[0] === undefined;
      case "isBoolean": return typeof a[0] === "boolean";
      case "isNumeric": {
        if (typeof a[0] === "boolean") return false;
        if (typeof a[0] === "number") return isFinite(a[0]);
        if (typeof a[0] === "string" && a[0].trim() !== "")
          return !isNaN(Number(a[0].trim()));
        return false;
      }
      case "isEmpty": return !S.truth(a[0]);
      case "hasKey": return S.haskey(a[0], a[1]);
      case "randomInteger":
        return a[0] + Math.floor(Math.random() * (a[1] - a[0] + 1));
      case "randomDecimal": return Math.random();
      case "randomFrom": return a[0][Math.floor(Math.random() * a[0].length)];
      case "today": return new Date().toISOString().slice(0, 10);
      case "currentTime": return new Date().toISOString();
      case "weekday": {
        const d = new Date(S.text(a[0]) + "T12:00:00Z");
        return ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday",
                "Friday", "Saturday"][d.getUTCDay()];
      }
      case "addDays": {
        const d = new Date(S.text(a[0]) + "T12:00:00Z");
        d.setUTCDate(d.getUTCDate() + S.toNum(a[1]));
        return d.toISOString().slice(0, 10);
      }
      case "daysBetween": {
        const d1 = new Date(S.text(a[0]) + "T12:00:00Z");
        const d2 = new Date(S.text(a[1]) + "T12:00:00Z");
        return Math.round((d2 - d1) / 86400000);
      }
      case "daysInMonth": {
        const ym = S.text(a[0]).slice(0, 7);
        const y = parseInt(ym.slice(0, 4)), mo = parseInt(ym.slice(5, 7));
        return new Date(Date.UTC(y, mo, 0)).getUTCDate();
      }
      case "startOfMonth": return S.text(a[0]).slice(0, 8) + "01";
      case "addMonths": {
        const d = new Date(S.text(a[0]) + "T12:00:00Z");
        const day = d.getUTCDate();
        d.setUTCDate(1);
        d.setUTCMonth(d.getUTCMonth() + S.toNum(a[1]));
        const last = new Date(Date.UTC(d.getUTCFullYear(),
          d.getUTCMonth() + 1, 0)).getUTCDate();
        d.setUTCDate(Math.min(day, last));
        return d.toISOString().slice(0, 10);
      }
      case "addYears": return S.fn("addMonths", [a[0], S.toNum(a[1]) * 12]);
      case "clock": return Date.now() / 1000;
      case "wait": return S.wait(S.toNum(a[0]));
      case "fileExists": return S.fexists(a[0]);
      case "fileSize": return S.fileSize(a[0]);
      case "isFile": return S.isFile(a[0]);
      case "isDirectory": return S.isDirectory(a[0]);
      case "listDirectory": return S.listDirectory();
      case "makeDirectory": return S.mkdir(a[0]);
      case "removeDirectory": return S.rmdir(a[0]);
      case "currentDirectory": return S.currentDirectory();
      case "changeDirectory": return S.chdir(a[0]);
      case "copyFile": return S.fcopy(a[0], a[1]);
      case "moveFile": return S.fmove(a[0], a[1]);
      case "deleteFile": return S.fdelete(a[0]);
      case "readFile": return S.fread(a[0]);
      case "writeFile": return S.fwrite(a[0], a[1], false);
      case "osName": return S.osName();
      case "homeDir": return S.homeDir();
      case "tempDir": return S.tempDir();
      case "pathJoin": return S.pathJoin(a[0], a[1]);
      case "baseName": return S.baseName(a[0]);
      case "getEnvironment": return "";
      case "commandArgs": return [];
      case "openInBrowser": window.open(S.text(a[0]), "_blank"); return null;
      case "exit": throw new SeplExit(S.toNum(a[0]));
      case "range": {
        const out = [];
        for (let i = 1; i <= S.toNum(a[0]); i++) out.push(i);
        return out;
      }
      case "runProgramSilent": case "runProgramNewCli":
        return S.runProgram(S.text(a[0]), a.slice(1));
    }
    for (const modName of Object.keys(S.modules)) {
      const m = S.modules[modName];
      if (typeof m[name] === "function") return m[name](...a);
    }
    throw new SeplError("The function '" + name +
      "' is not available in the browser backend");
  },

  // ---------- misc ----------
  async wait(seconds) {
    return new Promise(res => setTimeout(res, seconds * 1000));
  },
  busyCursor(busy) {
    document.body.style.cursor = busy ? "wait" : "";
  },
  focusNav(winName, forward) {
    const win = S.windows[winName];
    if (!win) return;
    const focusables = [...win.querySelectorAll("button, input, select, textarea")]
      .filter(el => !el.disabled && !el.classList.contains("hidden"));
    const idx = focusables.indexOf(document.activeElement);
    const next = focusables[(idx + (forward ? 1 : -1) + focusables.length) %
                            focusables.length];
    if (next) next.focus();
  },
  scaleImage(name, w, h) {
    const el = S.controls[name];
    if (!el || el.tagName !== "IMG")
      throw new SeplError("'" + name + "' is not an image control");
    el.style.width = S.toNum(w) + "px";
    el.style.height = S.toNum(h) + "px";
  },
  read(which, target, extra) {
    switch (which) {
      case "position": {
        const w = S.controls[target];
        return [w.offsetLeft, w.offsetTop];
      }
      case "size": {
        const w = S.controls[target];
        return [w.offsetWidth, w.offsetHeight];
      }
      case "maximized": return false;
      case "minimized": return false;
      case "scroll": {
        const el = S.controls[target];
        return [el.scrollLeft, el.scrollTop];
      }
      case "itemcount": {
        const el = S.controls[target];
        const kind = S.kinds[target];
        if (kind === "listview") return el.__rows.length;
        if (el.options) return el.options.length;
        throw new SeplError("'" + target + "' has no item count");
      }
      case "selectedrow": {
        const el = S.controls[target];
        const kind = S.kinds[target];
        if (kind === "listview") {
          const tr = el.querySelector("tr.selected");
          if (!tr) return null;
          return [...tr.cells].map(td => td.textContent);
        }
        if (el.selectedOptions) return el.selectedOptions.map(o => o.value);
        return null;
      }
      case "selectednumber": {
        const el = S.controls[target];
        const kind = S.kinds[target];
        if (kind === "listview") {
          const tr = el.querySelector("tr.selected");
          if (!tr) return null;
          return el.__rows.indexOf(tr) + 1;
        }
        if (el.selectedIndex !== undefined && el.selectedIndex >= 0)
          return el.selectedIndex + 1;
        return null;
      }
      case "statusfield": {
        const bar = S.controls[target];
        if (!bar || !bar.__fields)
          throw new SeplError("'" + target + "' is not a statusbar");
        const idx = Math.min(Math.max(1, S.toNum(extra)), bar.__fields) - 1;
        return bar.children[idx].textContent;
      }
      case "clipboard":
        return navigator.clipboard ? navigator.clipboard.readText() : "";
      case "mouse": return [S.mouse.x, S.mouse.y];
      case "dialogresult": return S.lastDialogResult;
      case "droppedfiles": return S.droppedFiles;
    }
    throw new SeplError("Unknown read '" + which + "'");
  },

  // ---------- event loop ----------
  async run(name) {
    if (name === null) {
      const names = Object.keys(S.windows);
      if (names.length === 0) throw new SeplError("No window to run");
      if (!S.windows[name] && !S.windows[names[0]].classList.contains("visible"))
        S.show(names[0]);
      for (const n of names)
        if (S.windows[n].classList.contains("visible")) { S.currentWindow = n; break; }
    } else {
      S.show(name);
    }
    const idleHandlers = (S.handlers["__app__"] || {})["idle"] || [];
    if (idleHandlers.length > 0) {
      let idleBusy = false;
      const idleTick = () => {
        if (!idleBusy) {
          idleBusy = true;
          Promise.all(idleHandlers.map(h => await0(h)))
            .finally(() => { idleBusy = false; });
        }
        requestAnimationFrame(idleTick);
      };
      requestAnimationFrame(idleTick);
    }
  },
  fatal(e) {
    if (e instanceof SeplExit) return;
    S.ensureConsole();
    const msg = "SEPL error: " + (e && e.message ? e.message : String(e));
    console.error(msg);
    const div = document.createElement("span");
    div.style.color = "#ff7b7b";
    div.textContent = msg + "\n";
    for (const c of S.consoles) c.appendChild(div);
    const ov = document.createElement("div");
    ov.className = "sepl-overlay sepl-error-overlay visible";
    ov.innerHTML = '<div class="sepl-dialog">' +
      '<div class="dlg-msg sepl-error-text"></div>' +
      '<div class="dlg-buttons"><button>Close</button></div></div>';
    ov.querySelector(".dlg-msg").textContent = msg +
      (e && e.stack ? "\n\n" + e.stack.split("\n").slice(0, 4).join("\n") : "");
    ov.querySelector("button").onclick = () => ov.remove();
    document.body.appendChild(ov);
  },
});

function await0(fn) {
  try {
    const r = fn();
    if (r && r.catch) r.catch(e => { if (!(e instanceof SeplExit)) S.fatal(e); });
  } catch (e) {
    if (!(e instanceof SeplExit)) S.fatal(e);
  }
}

if (typeof document !== "undefined" && document.addEventListener) {
  document.addEventListener("mousemove", (ev) => {
    S.mouse.x = ev.clientX;
    S.mouse.y = ev.clientY;
  });
}

if (typeof module !== "undefined" && module.exports) module.exports = S;
"""
