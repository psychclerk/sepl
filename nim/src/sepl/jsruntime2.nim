## SEPL.js runtime part 2: windows, layouts, controls, menus, events.

const RUNTIME_JS2* = r"""
Object.assign(S, {
  // ---------- windows ----------
  window(name) {
    const div = document.createElement("div");
    div.className = "sepl-window";
    if (Object.keys(S.windows).length === 0) div.classList.add("main");
    div.dataset.seplName = name;
    div.innerHTML = '<div class="sepl-titlebar"><span class="sepl-title"></span>' +
      '<span class="sepl-closebtn" title="Close">\u2715</span></div>' +
      '<div class="sepl-menubar" style="display:none"></div>' +
      '<div class="sepl-toolbar" style="display:none"></div>' +
      '<div class="sepl-content"></div>' +
      '<div class="sepl-statusbar" style="display:none"></div>';
    document.getElementById("sepl-desktop").appendChild(div);
    S.windows[name] = div;
    S.controls[name] = div;
    S.kinds[name] = "window";
    div.querySelector(".sepl-closebtn").addEventListener("click",
      () => await0(async () => { S.closewin(name); }));
    return div;
  },
  parts(name) {
    const w = S.windows[name];
    if (!w) throw new SeplError("Window '" + name + "' not found");
    return {
      title: w.querySelector(".sepl-title"),
      menubar: w.querySelector(".sepl-menubar"),
      toolbar: w.querySelector(".sepl-toolbar"),
      content: w.querySelector(".sepl-content"),
      statusbar: w.querySelector(".sepl-statusbar"),
    };
  },
  winprop(name, prop, a, b) {
    let winName = name === "__current__" ? S.currentWindow : name;
    const p = S.parts(winName);
    const w = S.windows[winName];
    switch (prop) {
      case "title": p.title.textContent = S.text(a); break;
      case "size":
        if (w.classList.contains("main")) break;
        w.style.width = S.toNum(a) + "px";
        w.style.height = S.toNum(b) + "px";
        break;
      case "position":
        if (w.classList.contains("main")) break;
        w.style.left = S.toNum(a) + "px";
        w.style.top = S.toNum(b) + "px";
        break;
      case "background":
        w.style.background = S.cssColor(S.text(a)); break;
      case "opacity":
        w.style.opacity = String(Math.max(0, Math.min(255, S.toNum(a))) / 255); break;
      case "fullscreen":
        if (S.truth(a) && document.fullscreenElement === null)
          document.documentElement.requestFullscreen().catch(() => {});
        if (!S.truth(a) && document.fullscreenElement !== null)
          document.exitFullscreen().catch(() => {});
        break;
      case "resizable": case "ontop": case "icon":
        break;
      case "minsize":
        w.style.minWidth = S.toNum(a) + "px";
        w.style.minHeight = S.toNum(b) + "px";
        break;
      case "maxsize":
        w.style.maxWidth = S.toNum(a) + "px";
        w.style.maxHeight = S.toNum(b) + "px";
        break;
      default:
        throw new SeplError("Unknown window property '" + prop + "'");
    }
  },
  show(name) {
    const w = S.windows[name];
    if (!w) throw new SeplError("Window '" + name + "' not found");
    w.classList.add("visible");
    S.currentWindow = name;
  },
  showModal(name) {
    const w = S.windows[name];
    if (!w) throw new SeplError("Window '" + name + "' not found");
    w.classList.add("visible", "modal");
    S.currentWindow = name;
    if (!w.__overlay) {
      const ov = document.createElement("div");
      ov.className = "sepl-modal-overlay";
      document.body.appendChild(ov);
      w.__overlay = ov;
    }
  },
  closewin(name) {
    const w = S.windows[name];
    if (!w) throw new SeplError("Window '" + name + "' not found");
    const handlers = (S.handlers[name] || {})["closed"] || [];
    if (handlers.length > 0) {
      S.closeVeto = false;
      for (const h of handlers) await0(h);
      if (S.closeVeto) return;
    }
    w.classList.remove("visible", "modal");
    if (w.__overlay) { w.__overlay.remove(); delete w.__overlay; }
    delete S.windows[name];
    if (S.dialogResolve && S.openDialogs && S.openDialogs[name]) {
      S.openDialogs[name] = false;
      const ov = document.querySelector(".sepl-overlay.visible");
      if (ov) ov.classList.remove("visible");
      const r = S.dialogResolve;
      S.dialogResolve = null;
      r();
    }
  },
  center(name) {
    const w = S.windows[name];
    if (!w || w.classList.contains("main")) return;
    requestAnimationFrame(() => {
      w.style.left = Math.max(0, (window.innerWidth - w.offsetWidth) / 2) + "px";
      w.style.top = Math.max(0, (window.innerHeight - w.offsetHeight) / 2) + "px";
    });
  },
  autofit(name) {
    const w = S.windows[name];
    if (!w || w.classList.contains("main")) return;
    w.style.width = "auto";
    w.style.height = "auto";
  },
  winState(name, state) {
    S.winprops = S.winprops || {};
    S.winprops[name] = S.winprops[name] || {};
    S.winprops[name][S.text(state)] = true;
  },
  cancelClose() { S.closeVeto = true; },

  // ---------- layouts ----------
  layout(kind, name, parent) {
    let host = S.controls[parent];
    if (!host) throw new SeplError("Parent '" + parent + "' not found");
    if (host.classList && host.classList.contains("sepl-window"))
      host = host.querySelector(".sepl-content");
    const div = document.createElement("div");
    div.className = "sepl-widget sepl-layout-" +
      ({vertical: "v", horizontal: "h", grid: "grid",
        scrollable: "scroll", tab: "tab"}[kind] || "v");
    if (kind === "tab") {
      div.innerHTML = '<div class="sepl-tabstrip"></div>' +
        '<div class="sepl-pages" style="display:flex;flex:1;min-height:0"></div>';
    }
    host.appendChild(div);
    S.controls[name] = div;
    S.kinds[name] = "layout";
    return div;
  },
  addTab(nbName, name, label) {
    const nb = S.controls[nbName];
    if (!nb || !nb.classList.contains("sepl-layout-tab"))
      throw new SeplError("Control '" + nbName + "' is not a tab layout");
    const strip = nb.querySelector(".sepl-tabstrip");
    const pages = nb.querySelector(".sepl-pages");
    const tab = document.createElement("div");
    tab.className = "sepl-tab";
    tab.textContent = label;
    const page = document.createElement("div");
    page.className = "sepl-tabpage";
    page.dataset.seplName = name;
    tab.addEventListener("click", () => S.selectTab(nb, tab, page));
    strip.appendChild(tab);
    pages.appendChild(page);
    S.controls[name] = page;
    S.kinds[name] = "tabpage";
    // like wx AddPage(select=True): the new page becomes the current one
    S.selectTab(nb, tab, page);
  },
  selectTab(nb, tab, page) {
    for (const t of nb.querySelectorAll(".sepl-tab")) t.classList.remove("active");
    for (const p of nb.querySelectorAll(".sepl-tabpage")) p.classList.remove("active");
    tab.classList.add("active");
    page.classList.add("active");
  },
  removeTab(nbName, tabName) {
    const page = S.controls[tabName];
    if (!page) throw new SeplError("No tab called '" + tabName + "' in '" + nbName + "'");
    const nb = S.controls[nbName];
    const tabs = [...nb.querySelectorAll(".sepl-tab")];
    const pages = [...nb.querySelectorAll(".sepl-tabpage")];
    const idx = pages.indexOf(page);
    if (idx >= 0) { tabs[idx].remove(); page.remove(); }
    delete S.controls[tabName];
  },

  // ---------- controls ----------
  control(kind, name, target, caption) {
    let host = S.controls[target];
    if (!host) throw new SeplError("Parent '" + target + "' not found");
    if (host.classList && host.classList.contains("sepl-window"))
      host = host.querySelector(".sepl-content");
    let el;
    switch (kind) {
      case "button":
        el = document.createElement("button");
        el.textContent = caption || name;
        break;
      case "label":
        el = document.createElement("div");
        el.className = "sepl-widget sepl-label";
        el.textContent = caption || "";
        break;
      case "heading":
        el = document.createElement("div");
        el.className = "sepl-widget sepl-heading";
        el.textContent = caption || "";
        break;
      case "textbox":
        el = document.createElement("input");
        el.type = "text";
        el.value = caption || "";
        break;
      case "textarea":
        el = document.createElement("textarea");
        el.rows = 4;
        el.value = caption || "";
        break;
      case "checkbox":
        el = document.createElement("input");
        el.type = "checkbox";
        break;
      case "dropdown": {
        el = document.createElement("select");
        for (const item of S.text(caption).split("\u0000").filter(x => x !== ""))
          el.add(new Option(item, item));
        break;
      }
      case "list": {
        el = document.createElement("select");
        el.size = 4;
        el.classList.add("sepl-list");
        break;
      }
      case "slider":
        el = document.createElement("input");
        el.type = "range";
        el.min = 0;
        el.max = 100;
        break;
      case "spinner":
        el = document.createElement("input");
        el.type = "number";
        break;
      case "progressbar": {
        el = document.createElement("progress");
        el.max = 100;
        el.value = caption ? S.toNum(caption) : 0;
        break;
      }
      case "listview": {
        el = document.createElement("div");
        el.classList.add("sepl-listview");
        el.innerHTML = "<table><thead></thead><tbody></tbody></table>";
        el.__rows = [];
        break;
      }
      case "tree": {
        el = document.createElement("div");
        el.classList.add("sepl-tree");
        el.innerHTML = "<ul></ul>";
        el.__selected = "";
        break;
      }
      case "codeeditor": {
        el = document.createElement("textarea");
        el.classList.add("sepl-codeeditor");
        el.spellcheck = false;
        break;
      }
      case "markdownviewer": {
        el = document.createElement("div");
        el.classList.add("sepl-markdown");
        break;
      }
      case "webview": {
        el = document.createElement("iframe");
        el.classList.add("sepl-webview");
        break;
      }
      case "image": {
        el = document.createElement("img");
        el.className = "sepl-widget";
        el.alt = "";
        if (caption) el.src = caption;
        break;
      }
      case "radiobutton": {
        const group = host.closest(".sepl-window, .sepl-tabpage, " +
          ".sepl-layout-v, .sepl-layout-h") || document.body;
        group.__seplRadio = (group.__seplRadio || 0) + 1;
        const wrap = document.createElement("div");
        wrap.className = "sepl-widget";
        const lab = document.createElement("label");
        lab.style.display = "flex";
        lab.style.alignItems = "center";
        lab.style.gap = "6px";
        el = document.createElement("input");
        el.type = "radio";
        el.name = "seplradio" + group.__seplRadio;
        lab.appendChild(el);
        const span = document.createElement("span");
        span.textContent = caption || name;
        lab.appendChild(span);
        el.__labelSpan = span;
        wrap.appendChild(lab);
        host.appendChild(wrap);
        S.controls[name] = el;
        S.kinds[name] = "radiobutton";
        return el;
      }
      case "three state checkbox": {
        el = document.createElement("input");
        el.type = "checkbox";
        el.indeterminate = true;
        break;
      }
      case "date picker":
        el = document.createElement("input");
        el.type = "date";
        break;
      case "font picker": {
        el = document.createElement("select");
        for (const f of ["Arial", "Courier New", "Georgia", "Segoe UI",
                         "Tahoma", "Times New Roman", "Verdana"])
          el.add(new Option(f, f));
        break;
      }
      case "color picker":
        el = document.createElement("input");
        el.type = "color";
        el.value = "#000000";
        break;
      case "separator": {
        el = document.createElement("div");
        el.style.minHeight = "6px";
        el.style.minWidth = "30px";
        el.style.borderTop = "1px solid #ccc";
        host.appendChild(el);
        S.kinds[name] = "separator";
        return el;
      }
      default:
        throw new SeplError("Unknown control kind '" + kind + "'");
    }
    if (el.tagName !== "IMG" && !el.classList.contains("sepl-listview") &&
        !el.classList.contains("sepl-tree"))
      el.classList.add("sepl-widget");
    host.appendChild(el);
    S.controls[name] = el;
    S.kinds[name] = kind;
    if (kind === "codeeditor") S.upgradeCodeEditorSoon(el);
    return el;
  },

  listColumn(lvName, label, width) {
    const lv = S.controls[lvName];
    if (!lv || !lv.__rows) throw new SeplError("Control '" + lvName + "' is not a list view");
    const th = document.createElement("th");
    th.textContent = label;
    if (width) th.style.width = S.toNum(width) + "px";
    lv.querySelector("thead").appendChild(th);
  },
  listRow(lvName, values) {
    const lv = S.controls[lvName];
    if (!lv || !lv.__rows) throw new SeplError("Control '" + lvName + "' is not a list view");
    const tr = document.createElement("tr");
    for (const v of values) {
      const td = document.createElement("td");
      td.textContent = S.text(v);
      tr.appendChild(td);
    }
    lv.querySelector("tbody").appendChild(tr);
    lv.__rows.push(tr);
    tr.addEventListener("click", () => S.selectLvRow(lvName, tr));
  },
  selectLvRow(lvName, tr) {
    const lv = S.controls[lvName];
    for (const r of lv.querySelectorAll("tr")) r.classList.remove("selected");
    tr.classList.add("selected");
    S.fire(lvName, "changed");
  },
  setLvRow(lvName, rowNo, values) {
    const lv = S.controls[lvName];
    if (!lv || !lv.__rows) throw new SeplError("Control '" + lvName + "' is not a list view");
    const tr = lv.__rows[S.toNum(rowNo) - 1];
    if (!tr) throw new SeplError("Row " + rowNo + " does not exist");
    const tds = tr.querySelectorAll("td");
    for (let i = 0; i < tds.length && i < values.length; i++)
      tds[i].textContent = S.text(values[i]);
  },
  sortLv(lvName, colNo) {
    const lv = S.controls[lvName];
    if (!lv || !lv.__rows) throw new SeplError("Control '" + lvName + "' is not a list view");
    const col = S.toNum(colNo) - 1;
    const tb = lv.querySelector("tbody");
    const rows = [...lv.__rows];
    rows.sort((a, b) => S.cmpFn(a.cells[col].textContent, b.cells[col].textContent));
    for (const r of rows) tb.appendChild(r);
    lv.__rows = rows;
  },

  treeBranch(treeName, name, label) {
    const tree = S.controls[treeName];
    if (!tree || !tree.classList.contains("sepl-tree"))
      throw new SeplError("Control '" + treeName + "' is not a tree");
    const parentUl = tree.querySelector("ul");
    return S.makeBranch(tree, parentUl, name, label);
  },
  makeBranch(tree, parentUl, name, label) {
    const li = document.createElement("li");
    const span = document.createElement("span");
    span.className = "tbranch";
    span.textContent = label;
    li.appendChild(span);
    const ul = document.createElement("ul");
    ul.style.display = "none";
    li.appendChild(ul);
    parentUl.appendChild(li);
    span.addEventListener("click", (ev) => {
      ev.stopPropagation();
      const open = ul.style.display === "none";
      ul.style.display = open ? "block" : "none";
      span.classList.toggle("open", open);
      S.fire(tree.dataset.seplTreeName || name,
             open ? "expanded" : "collapsed");
      S.fire(tree.dataset.seplTreeName || name, "changed");
      S.lastTreeSelection = label;
    });
    S.controls[name] = ul;
    S.kinds[name] = "branch";
    return ul;
  },
  treeLeaf(branchName, label) {
    const ul = S.controls[branchName];
    if (!ul || ul.tagName !== "UL")
      throw new SeplError("Control '" + branchName + "' is not a tree or branch");
    const li = document.createElement("li");
    const span = document.createElement("span");
    span.className = "tleaf";
    span.textContent = label;
    li.appendChild(span);
    ul.appendChild(li);
    span.addEventListener("click", (ev) => {
      ev.stopPropagation();
      const tree = ul.closest(".sepl-tree");
      for (const s of tree.querySelectorAll(".selected")) s.classList.remove("selected");
      span.classList.add("selected");
      S.lastTreeSelection = label;
      S.fire(tree.dataset.seplTreeName || branchName, "changed");
    });
  },

  // ---------- menus ----------
  menu(name, label, winName) {
    const wname = winName || S.currentWindow || "mainWindow";
    if (S.windows[wname]) S.currentWindow = wname;
    const bar = S.parts(wname).menubar;
    bar.style.display = "flex";
    const title = document.createElement("div");
    title.className = "sepl-menu-title";
    title.textContent = (label || name).replace(/&(.)/, "$1");
    const drop = document.createElement("div");
    drop.className = "sepl-dropdown";
    title.appendChild(drop);
    title.addEventListener("click", (ev) => {
      ev.stopPropagation();
      const was = title.classList.contains("open");
      for (const t of bar.querySelectorAll(".sepl-menu-title")) t.classList.remove("open");
      if (!was) title.classList.add("open");
    });
    bar.appendChild(title);
    S.controls[name] = title;
    S.kinds[name] = "menu";
    return title;
  },
  menuItem(menuName, label, shortcut, handler, opts) {
    const menu = S.controls[menuName];
    if (!menu) throw new SeplError("No menu called '" + menuName + "'");
    const drop = menu.querySelector(".sepl-dropdown");
    const item = document.createElement("div");
    item.className = "sepl-menu-item";
    const text = S.text(label);
    const checkSpan = document.createElement("span");
    checkSpan.className = "sepl-check";
    checkSpan.style.width = "14px";
    checkSpan.style.display = "inline-block";
    checkSpan.textContent = (opts && opts.radio) ? "\u2022" : "";
    item.appendChild(checkSpan);
    const labelSpan = document.createElement("span");
    labelSpan.textContent = text.replace(/&(.)/, "$1");
    item.appendChild(labelSpan);
    if (shortcut) {
      const sc = document.createElement("span");
      sc.className = "sepl-shortcut";
      sc.textContent = shortcut;
      item.appendChild(sc);
    }
    item.__checked = false;
    item.__radio = !!(opts && opts.radio);
    item.addEventListener("click", (ev) => {
      ev.stopPropagation();
      for (const t of document.querySelectorAll(".sepl-menu-title"))
        t.classList.remove("open");
      S.lastMenuLabel = text.replace(/&(.)/, "$1");
      if (item.__radio) {
        for (const sib of drop.querySelectorAll(".sepl-menu-item"))
          sib.querySelector(".sepl-check").textContent = "";
        checkSpan.textContent = "\u2022";
        item.__checked = true;
      } else if (item.__checkable) {
        item.__checked = !item.__checked;
        checkSpan.textContent = item.__checked ? "\u2713" : "";
      }
      if (handler) await0(handler);
    });
    drop.appendChild(item);
    if (opts && opts.name) S.menuItems[opts.name] = item;
    return item;
  },
  menuSeparator(menuName) {
    const menu = S.controls[menuName];
    if (!menu) throw new SeplError("No menu called '" + menuName + "'");
    const sep = document.createElement("div");
    sep.className = "sepl-menu-sep";
    menu.querySelector(".sepl-dropdown").appendChild(sep);
  },
  clearMenuItems(menuName) {
    const menu = S.controls[menuName];
    if (!menu) throw new SeplError("No menu called '" + menuName + "'");
    menu.querySelector(".sepl-dropdown").innerHTML = "";
  },
  removeMenuItem(name) {
    const item = S.menuItems[name];
    if (item) item.remove();
    delete S.menuItems[name];
  },
  popupMenu(menuName) {
    const title = S.controls[menuName];
    if (!title) throw new SeplError("No menu called '" + menuName + "'");
    for (const t of document.querySelectorAll(".sepl-menu-title"))
      t.classList.remove("open");
    title.classList.add("open");
  },
  submenu(menuName, name, label) {
    const menu = S.controls[menuName];
    if (!menu) throw new SeplError("No menu called '" + menuName + "'");
    const drop = menu.querySelector(".sepl-dropdown");
    const title = document.createElement("div");
    title.className = "sepl-menu-item";
    title.textContent = (label || name) + " \u25B8";
    const sub = document.createElement("div");
    sub.className = "sepl-dropdown";
    sub.style.left = "100%";
    sub.style.top = "0";
    title.appendChild(sub);
    title.addEventListener("mouseenter", () => { sub.style.display = "block"; });
    title.addEventListener("mouseleave", () => { sub.style.display = "none"; });
    drop.appendChild(title);
    S.controls[name] = title;
    S.kinds[name] = "menu";
  },

  // ---------- toolbar ----------
  toolbar(name, winName) {
    const bar = S.parts(winName).toolbar;
    bar.style.display = "flex";
    S.controls[name] = bar;
    S.kinds[name] = "toolbar";
  },
  tool(toolbarName, label, icon, handler) {
    const bar = S.controls[toolbarName];
    if (!bar) throw new SeplError("No toolbar called '" + toolbarName + "'");
    const el = document.createElement("div");
    el.className = "sepl-tool";
    const icons = {
      file: "\u{1F4C4}", open: "\u{1F4C2}", save: "\u{1F4BE}",
      "save-as": "\u{1F5C2}", quit: "\u{1F6AA}", run: "\u25B6",
      delete: "\u{1F5D1}", copy: "\u{1F4CB}", info: "\u2139",
      warn: "\u26A0", find: "\u{1F50D}",
    };
    const ic = document.createElement("span");
    ic.textContent = icons[icon] || "\u{1F527}";
    el.appendChild(ic);
    const lab = document.createElement("span");
    lab.textContent = label;
    el.appendChild(lab);
    el.addEventListener("click", () => { if (handler) await0(handler); });
    el.__label = label;
    bar.appendChild(el);
    return el;
  },
  toolbarSeparator(name) {
    const bar = S.controls[name];
    if (!bar) throw new SeplError("No toolbar called '" + name + "'");
    const sep = document.createElement("div");
    sep.className = "sepl-toolsep";
    bar.appendChild(sep);
  },

  // ---------- statusbar ----------
  statusbar(name, winName, fields) {
    const bar = S.parts(winName).statusbar;
    bar.style.display = "flex";
    bar.innerHTML = "";
    bar.__fields = Math.max(1, S.toNum(fields) || 1);
    for (let i = 0; i < bar.__fields; i++) {
      const f = document.createElement("div");
      f.className = "sepl-statusfield";
      f.style.flex = i === 0 ? "1" : "0 auto";
      bar.appendChild(f);
    }
    S.controls[name] = bar;
    S.kinds[name] = "statusbar";
  },
  statusfield(name, text, field) {
    const bar = S.controls[name];
    if (!bar || !bar.__fields)
      throw new SeplError("Control '" + name + "' is not a statusbar");
    const idx = Math.min(Math.max(1, field || 1), bar.__fields) - 1;
    bar.children[idx].textContent = S.text(text);
  },
  statusbarWidths(name, widths) {
    const bar = S.controls[name];
    if (!bar || !bar.__fields)
      throw new SeplError("Control '" + name + "' is not a statusbar");
    for (let i = 0; i < bar.__fields && i < widths.length; i++) {
      const wv = S.toNum(widths[i]);
      bar.children[i].style.flex = wv < 0 ? "1" : "0 0 " + wv + "px";
    }
  },

  // ---------- events ----------
  on(widget, event, fn) {
    if (!S.handlers[widget]) S.handlers[widget] = Object.create(null);
    if (!S.handlers[widget][event]) S.handlers[widget][event] = [];
    S.handlers[widget][event].push(fn);
    S.wire(widget, event);
  },
  wire(widget, event) {
    const el = S.controls[widget];
    if (!el) return;
    const key = event + ":" + widget;
    if (S.wired[key]) return;
    S.wired[key] = true;
    const fire = () => S.fire(widget, event);
    switch (event) {
      case "clicked": el.addEventListener("click", fire); break;
      case "doubleclicked": el.addEventListener("dblclick", fire); break;
      case "changed": {
        const kind = S.kinds[widget];
        if (["checkbox", "tristate", "radiobutton", "dropdown", "list",
             "slider", "spinner", "date picker", "color picker",
             "font picker"].includes(kind))
          el.addEventListener("change", fire);
        break;
      }
      case "entered":
        el.addEventListener("keydown", (ev) => { if (ev.key === "Enter") fire(); });
        break;
      case "keypressed": el.addEventListener("keydown", fire); break;
      case "focused": el.addEventListener("focus", fire); break;
      case "unfocused": el.addEventListener("blur", fire); break;
      case "hovered": case "hover": el.addEventListener("mouseenter", fire); break;
      case "unhovered": el.addEventListener("mouseleave", fire); break;
      case "rightclicked":
        el.addEventListener("contextmenu", (ev) => {
          ev.preventDefault();
          fire();
        });
        break;
      case "resized": {
        if (typeof ResizeObserver !== "undefined") {
          new ResizeObserver(fire).observe(el);
        }
        break;
      }
      case "dropped": {
        el.addEventListener("dragover", (ev) => ev.preventDefault());
        el.addEventListener("drop", (ev) => {
          ev.preventDefault();
          S.droppedFiles = [...ev.dataTransfer.files].map(f => f.name);
          fire();
        });
        break;
      }
      case "textchanged": el.addEventListener("change", fire); break;
      case "caretmoved": el.addEventListener("keyup", fire); break;
      case "idle": break;
    }
  },
  fire(widget, event) {
    const hs = (S.handlers[widget] || {})[event] || [];
    for (const h of hs) await0(h);
  },

  // ---------- Monaco code editor (loaded from CDN, textarea fallback) ----------
  monacoThemes: {
    light: { base: "vs", inherit: true, rules: [], colors: {} },
    dark: { base: "vs-dark", inherit: true, rules: [], colors: {} },
    monokai: {
      base: "vs-dark", inherit: true,
      rules: [
        { token: "", foreground: "f8f8f2", background: "272822" },
        { token: "comment", foreground: "75715e", fontStyle: "italic" },
        { token: "string", foreground: "e6db74" },
        { token: "keyword", foreground: "f92672" },
        { token: "number", foreground: "ae81ff" },
        { token: "type", foreground: "66d9ef", fontStyle: "italic" },
        { token: "function", foreground: "a6e22e" },
        { token: "delimiter", foreground: "f8f8f2" },
      ],
      colors: {
        "editor.background": "#272822",
        "editor.foreground": "#f8f8f2",
        "editorLineNumber.foreground": "#90908a",
      },
    },
    qbasic: {
      base: "vs", inherit: true,
      rules: [
        { token: "", foreground: "ffff55", background: "0000a8" },
        { token: "comment", foreground: "55ffff" },
        { token: "keyword", foreground: "ffffff" },
        { token: "string", foreground: "55ff55" },
        { token: "number", foreground: "ff55ff" },
      ],
      colors: {
        "editor.background": "#0000a8",
        "editor.foreground": "#ffff55",
        "editorLineNumber.foreground": "#aaaaaa",
      },
    },
  },
  monacoLang(language) {
    const l = (language || "").toLowerCase();
    return (l === "python" || l === "sepl") ? "python"
         : (l === "markdown" || l === "md") ? "markdown"
         : "plaintext";
  },
  upgradeCodeEditorSoon(el) {
    S.__monacoPending = S.__monacoPending || [];
    S.__monacoPending.push(el);
    if (S.__monacoState === "ready") { S.upgradePendingEditors(); return; }
    if (S.__monacoState) return;
    S.__monacoState = "loading";
    const CDN = "https://cdn.jsdelivr.net/npm/monaco-editor@0.52.2/min";
    const s = document.createElement("script");
    s.src = CDN + "/vs/loader.js";
    s.onload = () => {
      try {
        window.require.config({ paths: { vs: CDN + "/vs" } });
        window.require(["vs/editor/editor.main"], () => {
          S.__monacoState = "ready";
          for (const [name, t] of Object.entries(S.monacoThemes))
            monaco.editor.defineTheme(name, t);
          S.upgradePendingEditors();
        }, () => { S.__monacoState = "failed"; });
      } catch (e) { S.__monacoState = "failed"; }
    };
    s.onerror = () => { S.__monacoState = "failed"; };
    document.head.appendChild(s);
  },
  upgradePendingEditors() {
    const pending = S.__monacoPending || [];
    S.__monacoPending = [];
    for (const el of pending) S.upgradeCodeEditor(el);
  },
  upgradeCodeEditor(el) {
    if (el.__monaco || typeof monaco === "undefined") return;
    const parent = el.parentElement;
    if (!parent) return;
    const hostEl = document.createElement("div");
    hostEl.className = "sepl-widget sepl-monaco";
    if (el.style.width) hostEl.style.width = el.style.width;
    if (el.style.height) hostEl.style.height = el.style.height;
    parent.insertBefore(hostEl, el);
    el.classList.add("monaco-hidden");
    const ed = monaco.editor.create(hostEl, {
      value: el.value,
      language: el.__seplLanguage ? S.monacoLang(el.__seplLanguage) : "plaintext",
      theme: el.__seplTheme && S.monacoThemes[el.__seplTheme]
        ? el.__seplTheme : "vs",
      minimap: { enabled: false },
      automaticLayout: true,
      scrollBeyondLastLine: false,
      fontSize: 13,
      lineNumbers: "on",
      tabSize: 4,
    });
    el.__monaco = ed;
    el.__monacoHost = hostEl;
    const model = ed.getModel();
    el.__model = model;
    Object.defineProperty(el, "value", {
      get: () => model.getValue(),
      set: (v) => { if (model.getValue() !== v) model.setValue(String(v)); },
      configurable: true,
    });
    Object.defineProperty(el, "selectionStart", {
      get: () => { try { return model.getOffsetAt(ed.getSelection().getStartPosition()); } catch (e) { return 0; } },
      configurable: true,
    });
    Object.defineProperty(el, "selectionEnd", {
      get: () => { try { return model.getOffsetAt(ed.getSelection().getEndPosition()); } catch (e) { return 0; } },
      configurable: true,
    });
    Object.defineProperty(el, "readOnly", {
      get: () => {
        try { return ed.getOption(monaco.editor.EditorOption.readOnly); }
        catch (e) { return false; }
      },
      set: (v) => ed.updateOptions({ readOnly: !!v }),
      configurable: true,
    });
    el.setSelectionRange = (a, b) => {
      try {
        const p1 = model.getPositionAt(Math.max(0, S.toNum(a)));
        const p2 = model.getPositionAt(Math.max(0, S.toNum(b)));
        ed.setSelection(p1, p2);
        ed.revealPositionInCenter(p1);
      } catch (e) {}
    };
    el.select = () => { try { ed.setSelection(model.getFullModelRange()); } catch (e) {} };
    const origFocus = el.focus.bind(el);
    el.focus = () => { try { ed.focus(); } catch (e) { origFocus(); } };
    ed.onDidChangeModelContent(() => {
      el.dispatchEvent(new Event("change", { bubbles: true }));
    });
    ed.onDidChangeCursorPosition(() => {
      el.dispatchEvent(new Event("keyup", { bubbles: true }));
    });
  },
});
"""
