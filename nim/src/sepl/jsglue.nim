## SEPL.js glue: the S.gui dispatcher and the read/convert helpers the
## translator emits, bridging jsback's calls to the runtime parts.

const RUNTIME_JS_GLUE* = r"""
Object.assign(S, {
  contains(a, b) {
    if (typeof a === "string") return a.includes(S.text(b));
    if (Array.isArray(a)) {
      for (const it of a) if (S.eq(it, b)) return true;
      return false;
    }
    if (a instanceof Map) return a.has(S.text(b));
    throw new SeplError("contains expects text, a list or a dictionary");
  },
  setClipboard(v) {
    const t = S.text(v);
    if (navigator.clipboard) {
      navigator.clipboard.writeText(t).catch(() => {});
      return;
    }
    const ta = document.createElement("textarea");
    ta.value = t;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  },
  text_in(name) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    const kind = S.kinds[name];
    if (["textbox", "textarea", "codeeditor", "spinner", "date picker",
         "time picker", "color picker", "font picker"].includes(kind))
      return el.value;
    if (kind === "checkbox" || kind === "radiobutton" ||
        kind === "three state checkbox")
      return el.__labelSpan ? el.__labelSpan.textContent : "";
    if (kind === "button" || kind === "label" || kind === "heading")
      return el.textContent;
    if (kind === "menu")
      return el.firstChild ? el.firstChild.textContent : "";
    if (kind === "statusbar") return el.children[0].textContent;
    if (kind === "statusfield") return el.textContent;
    if (kind === "tool") return el.__label || "";
    if (kind === "tree") return S.lastTreeSelection || "";
    if (kind === "webview" || kind === "image") return el.src || "";
    if (kind === "markdownviewer") return el.innerHTML;
    if (el.options) return el.selectedIndex >= 0 ? el.value : "";
    if (el.__labelSpan) return el.__labelSpan.textContent;
    return el.textContent === undefined ? "" : el.textContent;
  },
  value_in(name) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    const kind = S.kinds[name];
    if (S.menuItems[name]) return S.menuItems[name].__checked;
    if (kind === "checkbox" || kind === "radiobutton") return el.checked;
    if (kind === "three state checkbox")
      return el.indeterminate ? "unknown" : el.checked;
    if (kind === "slider" || kind === "spinner" || kind === "progressbar")
      return S.toNum(el.value);
    if (kind === "dropdown" || kind === "list")
      return el.selectedIndex >= 0 ? el.value : "";
    if (kind === "layout" && el.classList.contains("sepl-layout-tab")) {
      const pages = [...el.querySelectorAll(".sepl-tabpage")];
      return pages.findIndex(p => p.classList.contains("active")) + 1;
    }
    if (kind === "listview") {
      const tr = el.querySelector("tr.selected");
      return tr ? el.__rows.indexOf(tr) + 1 : 0;
    }
    if (kind === "tree") return S.lastTreeSelection || "";
    if (el.value !== undefined && el.tagName !== "DIV" &&
        el.tagName !== "BUTTON")
      return el.value;
    throw new SeplError("'" + name + "' has no value");
  },
  selection_in(name) {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    const kind = S.kinds[name];
    if (kind === "list" || kind === "dropdown" ||
        kind === "font picker")
      return el.selectedIndex >= 0 ? el.value : "";
    if (kind === "listview") {
      const tr = el.querySelector("tr.selected");
      if (!tr) return "";
      return [...tr.cells].map(td => td.textContent);
    }
    if (kind === "tree") return S.lastTreeSelection || "";
    if (el.options) return el.selectedIndex >= 0 ? el.value : "";
    throw new SeplError("'" + name + "' has no selection");
  },
  convert(v, ttype) {
    switch (S.text(ttype)) {
      case "number": case "decimal":
        return S.toNum(v);
      case "integer": case "whole":
        return Math.trunc(S.toNum(v));
      case "text": case "string":
        return S.text(v);
      case "boolean": return S.truth(v);
      case "list": return [...S.iter(v)];
      default:
        throw new SeplError("Cannot convert to '" + S.text(ttype) + "'");
    }
  },
  errmsg(e) {
    return e && e.message ? e.message : String(e);
  },
  winlayout(winName, layoutName) {
    const w = S.windows[winName];
    const lay = S.controls[layoutName];
    if (!w) throw new SeplError("Window '" + winName + "' not found");
    if (!lay) throw new SeplError("Layout '" + layoutName + "' not found");
    const content = w.querySelector(".sepl-content");
    if (lay.parentElement !== content) content.appendChild(lay);
    S.currentWindow = winName;
  },
  gui(kind, a, b, c, handler, ...extras) {
    switch (kind) {
      case "layout": return S.layout(a, b, c);
      case "menu": return S.menu(a, b, c);
      case "menuitem": {
        const name = extras[0] || "";
        const opt = extras[1] || "";
        return S.menuItem(b, a, c, handler, {
          name,
          checkable: opt === "checkable",
          radio: opt === "radio",
        });
      }
      case "submenu": return S.submenu(c, a, b);
      case "menuseparator": return S.menuSeparator(a);
      case "menuclear": return S.clearMenuItems(a);
      case "menuitemremove": return S.removeMenuItem(a);
      case "popupmenu": return S.popupMenu(a);
      case "toolbar": return S.toolbar(a, b);
      case "tool": {
        const parts = a.split("|");
        const icsc = (c || "|").split("|");
        const el = S.tool(b, parts[1], icsc[0], handler);
        el.dataset.seplName = parts[0];
        S.controls[parts[0]] = el;
        S.kinds[parts[0]] = "tool";
        return el;
      }
      case "separator": return S.toolbarSeparator(a);
      case "statusbar": return S.statusbar(a, b, extras[0]);
      case "msgbox": S.msgbox(S.text(extras[0]), a); return;
      case "tab": return S.addTab(c, a, b);
      case "column": return S.listColumn(b, a, extras[0]);
      case "listrow": return S.listRow(a, extras[0] || []);
      case "treebranch": {
        const tree = S.controls[c];
        if (tree && !tree.dataset.seplTreeName) tree.dataset.seplTreeName = c;
        return S.treeBranch(c, a, b);
      }
      case "treeleaf": {
        const ul = S.controls[b];
        const tree = ul && ul.closest(".sepl-tree");
        if (tree && !tree.dataset.seplTreeName) tree.dataset.seplTreeName = b;
        return S.treeLeaf(b, extras[0]);
      }
      case "setrow": return S.setLvRow(a, extras[0], extras[1] || []);
      case "insertat": {
        const el = S.controls[a];
        if (!el) throw new SeplError("Control '" + a + "' not found");
        const v = S.text(extras[0]);
        const pos = Math.max(0, S.toNum(extras[1]) - 1);
        if (S.kinds[a] === "listview") {
          const tbody = el.querySelector("tbody");
          const tr = document.createElement("tr");
          for (const cell of v.split("\u0000")) {
            const td = document.createElement("td");
            td.textContent = cell;
            tr.appendChild(td);
          }
          const ref = el.__rows[pos] || null;
          tbody.insertBefore(tr, ref);
          el.__rows.splice(pos, 0, tr);
          tr.addEventListener("click", () => S.selectLvRow(a, tr));
        } else if (el.options) {
          el.add(new Option(v, v), pos);
        } else {
          throw new SeplError("'" + a + "' does not support insert at");
        }
        return;
      }
      case "removerow": {
        const el = S.controls[a];
        if (!el) throw new SeplError("Control '" + a + "' not found");
        const row = S.toNum(extras[0]) - 1;
        if (S.kinds[a] === "listview") {
          const tr = el.__rows[row];
          if (!tr) throw new SeplError("Row " + (row + 1) + " does not exist");
          tr.remove();
          el.__rows.splice(row, 1);
        } else if (el.options) {
          if (row < 0 || row >= el.options.length)
            throw new SeplError("Row " + (row + 1) + " does not exist");
          el.remove(row);
        } else {
          throw new SeplError("'" + a + "' has no rows");
        }
        return;
      }
      case "sortcol": return S.sortLv(a, extras[0]);
      case "scrollset": {
        const el = S.controls[a];
        if (!el) throw new SeplError("Control '" + a + "' not found");
        el.scrollLeft = S.toNum(extras[0]);
        el.scrollTop = S.toNum(extras[1]);
        return;
      }
      case "statusbarwidths": return S.statusbarWidths(a, extras[0] || []);
      case "colwidth": {
        const lv = S.controls[a];
        if (!lv || !lv.__rows)
          throw new SeplError("Control '" + a + "' is not a list view");
        for (const th of lv.querySelectorAll("th")) {
          if (th.textContent === S.text(b)) {
            th.style.width = S.toNum(extras[0]) + "px";
            return;
          }
        }
        throw new SeplError("No column called '" + b + "' in '" + a + "'");
      }
      case "scaleimage":
        return S.scaleImage(a, extras[0], extras[1]);
      case "focusnav": return S.focusNav(a, extras[0]);
      case "cursor": return S.busyCursor(extras[0]);
      case "hide": return S.hideControl(a);
      case "showctl": return S.showControl(a);
      case "focus": return S.focusControl(a);
      case "destroy": return S.destroyControl(a);
      case "winstate": return S.winState(a, b);
      default: {
        let k = kind;
        if (k === "radio button") k = "radiobutton";
        const el = S.control(k, a, b, extras[0] === undefined ? "" : S.text(extras[0]));
        if (c) el.style.textAlign = c;
        return el;
      }
    }
  },
});

if (typeof S.control !== "undefined") {
  const __origControl = S.control;
  S.control = function(kind, name, target, caption) {
    if (kind === "time picker") {
      let host = S.controls[target];
      if (!host) throw new SeplError("Parent '" + target + "' not found");
      if (host.classList && host.classList.contains("sepl-window"))
        host = host.querySelector(".sepl-content");
      const el = document.createElement("input");
      el.type = "time";
      el.classList.add("sepl-widget");
      host.appendChild(el);
      S.controls[name] = el;
      S.kinds[name] = "time picker";
      return el;
    }
    return __origControl(kind, name, target, caption);
  };
}

const __origCtlprop = S.ctlprop;
S.ctlprop = function(name, prop, value) {
  if (prop === "alignment") {
    const el = S.controls[name];
    if (!el) throw new SeplError("Control '" + name + "' not found");
    const v = S.text(value);
    if (v === "left" || v === "right" || v === "center") {
      el.style.textAlign = v;
      return;
    }
    throw new SeplError("Unknown alignment '" + v +
      "' (use aligned left, aligned right or aligned center)");
  }
  return __origCtlprop(name, prop, value);
};

S.openDialogs = Object.create(null);
const __origShowDialog = S.showDialog;
S.showDialog = async function(name) {
  S.openDialogs[name] = true;
  return __origShowDialog(name);
};
const __origClosewin = S.closewin;
S.closewin = function(name) {
  if (S.openDialogs && S.openDialogs[name]) S.lastDialogResult = "close";
  return __origClosewin(name);
};

if (typeof localStorage !== "undefined") S.loadFs();

if (typeof document === "undefined" && typeof process !== "undefined") {
  S.ensureConsole = function() {};
  S.say = function(text, color, ending) {
    if (color) {
      const cn = S.text(color);
      if (!(["black", "red", "green", "yellow", "blue", "magenta", "cyan",
             "white", "gray", "brightblack", "brightred", "brightgreen",
             "brightyellow", "brightblue", "brightmagenta", "brightcyan",
             "brightwhite"].includes(cn)))
        throw new SeplError("Unknown color '" + cn + "'");
    }
    console.log(text);
  };
  S.cls = function() {};
  S.fatal = function(e) {
    if (e instanceof SeplExit) { process.exitCode = 0; return; }
    process.exitCode = 1;
    console.error("SEPL error: " + (e && e.message ? e.message : String(e)));
  };
}
"""
