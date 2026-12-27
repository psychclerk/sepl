## Page CSS and HTML template for the SEPL browser backend.

const RUNTIME_CSS* = r"""
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body { height: 100%; }
body {
  font-family: "Segoe UI", system-ui, sans-serif;
  background: #1e2229;
  color: #e8e8e8;
  overflow: hidden;
}
#sepl-desktop { position: fixed; inset: 0; overflow: hidden; }
.sepl-window {
  position: absolute;
  background: #f4f4f4;
  color: #202020;
  border: 1px solid #555;
  border-radius: 8px;
  box-shadow: 0 10px 30px rgba(0,0,0,.5);
  display: none;
  flex-direction: column;
  overflow: hidden;
  min-width: 200px;
  min-height: 120px;
  /* keep children's z-indexes (menubar, dropdowns) inside this window so
     they can never paint over other windows */
  isolation: isolate;
}
/* a window shown as a dialog: above everything, with a dim backdrop */
.sepl-window.modal { z-index: 700; }
.sepl-modal-overlay {
  position: fixed; inset: 0;
  background: rgba(10, 12, 16, .35);
  z-index: 650;
}
/* the main window fills the whole browser window */
.sepl-window.main {
  left: 0 !important; top: 0 !important;
  width: 100% !important; height: 100% !important;
  border: none; border-radius: 0; box-shadow: none;
}
.sepl-window.visible { display: flex; }
.sepl-titlebar {
  background: #2d3748;
  color: #fff;
  padding: 6px 12px;
  font-size: 13px;
  font-weight: 600;
  cursor: default;
  user-select: none;
  flex: 0 0 auto;
  display: flex;
  justify-content: space-between;
}
.sepl-titlebar .sepl-closebtn { cursor: pointer; padding: 0 6px; }
.sepl-menubar {
  background: #eef0f3;
  border-bottom: 1px solid #ccc;
  display: flex;
  flex: 0 0 auto;
  font-size: 13px;
  position: relative;
  z-index: 30;
}
.sepl-menu-title { padding: 5px 10px; cursor: default; position: relative; }
.sepl-menu-title:hover, .sepl-menu-title.open { background: #d7dce3; }
.sepl-dropdown {
  display: none;
  position: absolute;
  top: 100%;
  left: 0;
  background: #fff;
  color: #222;
  border: 1px solid #bbb;
  border-radius: 4px;
  box-shadow: 0 6px 18px rgba(0,0,0,.25);
  min-width: 180px;
  z-index: 100;
}
.sepl-menu-title.open .sepl-dropdown { display: block; }
.sepl-menu-item { padding: 6px 14px; display: flex; gap: 8px; cursor: default; white-space: nowrap; }
.sepl-menu-item:hover { background: #e8f0fe; }
.sepl-menu-item.disabled { color: #aaa; pointer-events: none; }
.sepl-menu-item .sepl-shortcut { margin-left: auto; color: #888; padding-left: 18px; }
.sepl-menu-sep { height: 1px; background: #ddd; margin: 4px 8px; }
.sepl-toolbar {
  background: #f0f1f4;
  border-bottom: 1px solid #ccc;
  display: flex;
  gap: 4px;
  padding: 4px 6px;
  flex: 0 0 auto;
  align-items: center;
}
.sepl-tool {
  padding: 4px 8px;
  border: 1px solid transparent;
  border-radius: 4px;
  cursor: pointer;
  font-size: 12px;
  display: flex;
  align-items: center;
  gap: 4px;
}
.sepl-tool:hover { background: #e2e8f0; border-color: #cbd5e0; }
.sepl-toolsep { width: 1px; align-self: stretch; background: #ccc; margin: 2px 4px; }
/* a window's direct widgets stack vertically (like the desktop runtimes) */
.sepl-content { flex: 1 1 auto; overflow: auto; display: flex; flex-direction: column; }
.sepl-statusbar {
  border-top: 1px solid #ccc;
  background: #eef0f3;
  font-size: 12px;
  display: flex;
  flex: 0 0 auto;
}
.sepl-statusfield { padding: 4px 10px; border-right: 1px solid #ddd; overflow: hidden; white-space: nowrap; }
.sepl-layout-v { display: flex; flex-direction: column; gap: 6px; padding: 6px; flex: 1; }
.sepl-layout-h { display: flex; flex-direction: row; gap: 6px; padding: 6px; flex: 1; align-items: stretch; flex-wrap: wrap; }
.sepl-layout-grid { display: grid; grid-template-columns: auto 1fr; gap: 6px 10px; padding: 6px; flex: 1; align-content: start; }
.sepl-layout-scroll { overflow: auto; flex: 1; padding: 6px; }
/* large widgets expand to fill the space left in their column/tab page */
.sepl-layout-v > textarea, .sepl-layout-v > .sepl-listview,
.sepl-layout-v > .sepl-tree, .sepl-layout-v > select.sepl-list,
.sepl-layout-v > .sepl-codeeditor, .sepl-layout-v > .sepl-markdown,
.sepl-layout-v > .sepl-webview,
.sepl-tabpage > textarea, .sepl-tabpage > .sepl-listview,
.sepl-tabpage > .sepl-tree, .sepl-tabpage > select.sepl-list,
.sepl-tabpage > .sepl-codeeditor, .sepl-tabpage > .sepl-markdown,
.sepl-tabpage > .sepl-webview { flex: 1 1 auto; min-height: 0; }
.sepl-layout-tab { display: flex; flex-direction: column; flex: 1; background: #e8eaee; border: 1px solid #ccc; border-radius: 4px; min-height: 80px; }
/* Monaco hosts replace (hidden) code editor textareas; keep the same fill */
.sepl-monaco { flex: 1 1 auto; min-height: 0; min-width: 0; }
.sepl-codeeditor.monaco-hidden { display: none; }
.sepl-tabstrip { display: flex; background: #d5d9df; border-bottom: 1px solid #bbb; flex: 0 0 auto; flex-wrap: wrap; }
.sepl-tab {
  padding: 6px 14px;
  font-size: 13px;
  cursor: pointer;
  border: 1px solid transparent;
  border-bottom: none;
  border-radius: 6px 6px 0 0;
}
.sepl-tab.active { background: #f4f4f4; border-color: #bbb; font-weight: 600; }
.sepl-tabpage { display: none; flex: 1; overflow: auto; }
.sepl-tabpage.active { display: flex; flex-direction: column; }
.sepl-widget { font-size: 13px; }
.sepl-widget.hidden { display: none !important; }
button.sepl-widget, input.sepl-widget, select.sepl-widget, textarea.sepl-widget {
  font: inherit;
  padding: 5px 8px;
  border: 1px solid #b6bcc6;
  border-radius: 4px;
  background: #fff;
  color: #222;
}
button.sepl-widget { cursor: pointer; background: #f6f7f9; }
button.sepl-widget:hover { background: #e8ecf1; }
.sepl-heading { font-size: 19px; font-weight: 700; margin: 4px 0; }
.sepl-label { align-self: center; }
.sepl-list { min-height: 90px; }
.sepl-list option { padding: 3px 6px; }
.sepl-listview { border: 1px solid #b6bcc6; border-radius: 4px; background: #fff; color: #222; overflow: auto; min-height: 90px; }
.sepl-listview table { border-collapse: collapse; width: 100%; font-size: 13px; }
.sepl-listview th { background: #e8eaee; text-align: left; padding: 4px 8px; border-bottom: 1px solid #ccc; position: sticky; top: 0; }
.sepl-listview td { padding: 4px 8px; border-bottom: 1px solid #eee; cursor: default; }
.sepl-listview tr.selected td { background: #cfe3ff; }
.sepl-listview.gridlines td { border-right: 1px solid #ddd; }
.sepl-tree { border: 1px solid #b6bcc6; border-radius: 4px; background: #fff; color: #222; padding: 4px; overflow: auto; min-height: 90px; }
.sepl-tree ul { list-style: none; padding-left: 16px; }
.sepl-tree > ul { padding-left: 4px; }
.sepl-tree .tbranch { cursor: pointer; }
.sepl-tree .tbranch::before { content: "\25B8  "; color: #666; }
.sepl-tree .tbranch.open::before { content: "\25BE  "; }
.sepl-tree .tleaf { cursor: default; padding-left: 14px; }
.sepl-tree .selected { background: #cfe3ff; }
.sepl-codeeditor {
  font-family: Consolas, "Courier New", monospace;
  min-height: 140px;
  white-space: pre;
  tab-size: 4;
}
.sepl-markdown { border: 1px solid #b6bcc6; border-radius: 4px; background: #fff; color: #222; padding: 10px 14px; overflow: auto; min-height: 80px; }
.sepl-markdown h1, .sepl-markdown h2, .sepl-markdown h3 { margin: 8px 0 4px; }
.sepl-markdown ul { padding-left: 22px; }
.sepl-markdown code { background: #f0f0f0; padding: 1px 4px; border-radius: 3px; }
.sepl-webview { border: 1px solid #b6bcc6; border-radius: 4px; background: #fff; flex: 1; min-height: 100px; }
.sepl-console {
  position: fixed;
  bottom: 0; left: 0; right: 0;
  height: 140px;
  background: #14171c;
  color: #cfe8cf;
  font-family: Consolas, monospace;
  font-size: 12px;
  overflow: auto;
  padding: 6px 10px;
  white-space: pre-wrap;
  border-top: 2px solid #333;
  display: none;
  z-index: 500;
}
.sepl-console.visible { display: block; }
.sepl-overlay {
  position: fixed; inset: 0;
  background: rgba(10, 12, 16, .45);
  display: none;
  align-items: center;
  justify-content: center;
  z-index: 1000;
}
.sepl-overlay.visible { display: flex; }
.sepl-dialog {
  background: #f7f7f8;
  color: #222;
  border-radius: 8px;
  box-shadow: 0 16px 48px rgba(0,0,0,.55);
  padding: 18px 22px;
  min-width: 320px;
  max-width: 80vw;
}
.sepl-dialog .dlg-msg { margin-bottom: 14px; white-space: pre-wrap; }
.sepl-dialog .dlg-buttons { display: flex; gap: 8px; justify-content: flex-end; }
.sepl-dialog .dlg-buttons button { min-width: 80px; }
.sepl-error-overlay .sepl-dialog { border: 2px solid #b91c1c; }
.sepl-error-text { font-family: Consolas, monospace; font-size: 12px; white-space: pre-wrap; max-height: 50vh; overflow: auto; }
"""

const PAGE_TMPL* = r"""<!DOCTYPE html>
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
<script>
@@PROGRAM@@
</script>
</body>
</html>
"""
