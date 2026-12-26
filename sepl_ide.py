"""
sepl_ide.py — a PWCT-style visual IDE for SEPL.

Programs are built as a tree of colored "steps" picked from a Components
Browser on the left, edited through small forms, and generated into SEPL
source code. Existing .se files can be opened and shown as steps.

Run it with:
    python sepl.py --ide [file.se]
    python sepl_ide.py [file.se]
"""

import os
import subprocess
import sys
import tempfile

_HERE = os.path.dirname(os.path.abspath(__file__))
if _HERE not in sys.path:
    sys.path.insert(0, _HERE)

import wx
import sepl


# --------------------------------------------------------------------------
# Component palette
# --------------------------------------------------------------------------

def _c(cid, cat, label, fields, gen, block=False, end=""):
    return {"id": cid, "cat": cat, "label": label, "fields": fields,
            "gen": gen, "block": block, "end": end}


COMPONENTS = {}
_ORDER = []


def _reg(comp):
    COMPONENTS[comp["id"]] = comp
    _ORDER.append(comp["id"])


_reg(_c("new_window", "Program", "Create a window",
        [("name", "Window name", "mainWindow")],
        lambda f: f"create a window called {f['name']}"))
_reg(_c("window_title", "Program", "Set window title (its)",
        [("text", "Title expression", '"My App"', "expr")],
        lambda f: f"set its title to {f['text']}"))
_reg(_c("window_size", "Program", "Set window size (its)",
        [("w", "Width", "400"), ("h", "Height", "300")],
        lambda f: f'set its size to {f["w"]} by {f["h"]}'))
_reg(_c("window_position", "Program", "Move a window",
        [("win", "Window", "mainWindow"), ("x", "Left", "100"),
         ("y", "Top", "50")],
        lambda f: f'set {f["win"]} position to {f["x"]} by {f["y"]}'))
_reg(_c("center_window", "Program", "Center the window",
        [("win", "Window", "mainWindow")],
        lambda f: f"center the window {f['win']}"))
_reg(_c("show_window", "Program", "Show the window",
        [("win", "Window", "mainWindow")],
        lambda f: f"show {f['win']}"))
_reg(_c("run_loop", "Program", "Run the event loop",
        [], lambda f: "run the event loop"))
_reg(_c("close_window", "Program", "Close a window",
        [("win", "Window", "mainWindow")],
        lambda f: f"close the window {f['win']}"))
_reg(_c("autofit", "Program", "Autofit a window",
        [("win", "Window", "mainWindow")],
        lambda f: f"autofit the window {f['win']}"))
_reg(_c("hide_window", "Program", "Hide a window",
        [("win", "Window", "mainWindow")],
        lambda f: f"hide the window {f['win']}"))
_reg(_c("maximize_window", "Program", "Maximize the window",
        [("win", "Window", "mainWindow")],
        lambda f: f"maximize the window {f['win']}"))
_reg(_c("minimize_window", "Program", "Minimize the window",
        [("win", "Window", "mainWindow")],
        lambda f: f"minimize the window {f['win']}"))
_reg(_c("restore_window", "Program", "Restore the window",
        [("win", "Window", "mainWindow")],
        lambda f: f"restore the window {f['win']}"))
_reg(_c("create_dialog", "Program", "Create a dialog (subwindow)",
        [("name", "Dialog name", "aboutDlg")],
        lambda f: f"create a dialog called {f['name']}"))
_reg(_c("show_dialog", "Program", "Show a dialog (waits until closed)",
        [("win", "Dialog", "aboutDlg")],
        lambda f: f"show {f['win']} as a dialog"))
_reg(_c("cancel_close", "Events", "Cancel the window close",
        [], lambda f: "cancel the close"))
_reg(_c("write_file", "Files", "Write to a file",
        [("value", "Content expression", '"hello"', "expr"),
         ("path", "File path expression", '"note.txt"', "expr")],
        lambda f: f"write {f['value']} to the file {f['path']}"))
_reg(_c("append_file", "Files", "Append to a file",
        [("value", "Content expression", '"more"', "expr"),
         ("path", "File path expression", '"note.txt"', "expr")],
        lambda f: f"append {f['value']} to the file {f['path']}"))
_reg(_c("statusbar", "Program", "Add a statusbar",
        [("name", "Statusbar name", "statusBar"),
         ("win", "Window", "mainWindow"),
         ("fields", "Number of fields (or blank)", "")],
        lambda f: (f"add a statusbar called {f['name']} on {f['win']}"
                   + (f" with {f['fields']} fields" if f["fields"] else ""))))
_reg(_c("statusbar_text", "Program", "Set statusbar text",
        [("name", "Statusbar", "statusBar"),
         ("text", "Text expression", '"Ready"', "expr")],
        lambda f: f"set {f['name']} text to {f['text']}"))

_reg(_c("say", "Output", "Say (print) text",
        [("text", "Expression", '"Hello"', "expr"),
         ("end", "End with (blank = newline)", "")],
        lambda f: (f"say {f['text']}"
                   + (f" end with {f['end']}" if f.get("end") else ""))))
_reg(_c("say_color", "Output", "Say text in a color",
        [("text", "Expression", '"Important!"', "expr"), ("color", "Color (name or expression)", "red"),
         ("end", "End with (blank = newline)", "")],
        lambda f: (f"say {f['text']} in {f['color']}"
                   + (f" end with {f['end']}" if f.get("end") else ""))))
_reg(_c("note", "Output", "Note (comment)",
        [("text", "Note text", "explain the program here")],
        lambda f: f"Note that {f['text']}"))
_reg(_c("show_info", "Output", "Show an info box",
        [("text", "Message", '"Done"', "expr")],
        lambda f: f'show an info saying {f["text"]}'))
_reg(_c("show_warning", "Output", "Show a warning box",
        [("text", "Message", '"Careful"', "expr")],
        lambda f: f'show a warning saying {f["text"]}'))
_reg(_c("show_error", "Output", "Show an error box",
        [("text", "Message", '"Something went wrong"', "expr")],
        lambda f: f'show an error saying {f["text"]}'))

_reg(_c("ask_text", "Input", "Ask for text",
        [("var", "Variable", "name"), ("prompt", "Prompt expression", '"What is your name?"', "expr")],
        lambda f: f'{f["var"]} = ask {f["prompt"]}'))
_reg(_c("ask_number", "Input", "Ask for a number",
        [("var", "Variable", "age"), ("prompt", "Prompt expression", '"How old are you?"', "expr")],
        lambda f: f'{f["var"]} = ask for a number saying {f["prompt"]}'))
_ASK_DLG = {"yesnocancel": "ask yes no cancel saying",
            "okcancel": "ask ok cancel saying",
            "retrycancel": "ask retry cancel saying"}
_reg(_c("ask_dialog", "Input", "Ask with a dialog (yes/no/cancel...)",
        [("var", "Variable", "answer"), ("kind", "yesnocancel, okcancel or retrycancel", "yesnocancel"),
         ("prompt", "Prompt expression", '"Save the changes?"', "expr")],
        lambda f: f'{f["var"]} = {_ASK_DLG.get(f["kind"], _ASK_DLG["yesnocancel"])} {f["prompt"]}'))
_reg(_c("file_dialog", "Input", "Pick a file with a dialog",
        [("var", "Variable", "pickedFile"), ("kind", "open or save", "open")],
        lambda f: f'{f["var"]} = the file to {f["kind"]}'))

_reg(_c("assign", "Variables", "Set a variable",
        [("name", "Variable", "total"), ("value", "Expression", "0", "expr")],
        lambda f: f'{f["name"]} = {f["value"]}'))
_reg(_c("list_add", "Variables", "Add to a list",
        [("value", "Value expression", '"new item"', "expr"),
         ("name", "List", "fruitList")],
        lambda f: f"add {f['value']} to {f['name']}"))
_reg(_c("list_set_item", "Variables", "Set a list item",
        [("name", "List", "fruitList"), ("index", "Index expression", "1", "expr"),
         ("value", "Value expression", '"apple"', "expr")],
        lambda f: f"set item {f['index']} in {f['name']} to {f['value']}"))
_reg(_c("constant", "Variables", "Define a constant",
        [("value", "Value expression", "3.14159", "expr"), ("name", "Name", "piValue")],
        lambda f: f"define {f['value']} as {f['name']}"))

_reg(_c("if", "Logic", "If", [("cond", "Condition expression", 'name == "Bob"', "expr")],
        lambda f: f"if {f['cond']}:", block=True, end="end if"))
_reg(_c("otherwise", "Logic", "Otherwise",
        [], lambda f: "otherwise:"))
_reg(_c("repeat_times", "Logic", "Repeat n times",
        [("count", "Count expression", "5", "expr")],
        lambda f: f"repeat {f['count']} times:", block=True, end="end repeat"))
_reg(_c("repeat_while", "Logic", "Repeat while",
        [("cond", "Condition expression", "count <= 3", "expr")],
        lambda f: f"repeat while {f['cond']}:", block=True, end="end repeat"))
_reg(_c("repeat_until", "Logic", "Repeat until",
        [("cond", "Condition expression", "count == 10", "expr")],
        lambda f: f"repeat until {f['cond']}:", block=True, end="end repeat"))
_reg(_c("for_each", "Logic", "For each item",
        [("var", "Item variable", "fruit"),
         ("collection", "List or dictionary expression", "fruitList", "expr")],
        lambda f: f"for each {f['var']} in {f['collection']}:",
        block=True, end="end repeat"))
_reg(_c("skip", "Logic", "Skip this repetition", [],
        lambda f: "skip this repetition"))
_reg(_c("stop", "Logic", "Stop repeating", [],
        lambda f: "stop repeating"))

_reg(_c("task_def", "Tasks", "Define a task",
        [("name", "Task name", "doWork")],
        lambda f: f"define a task called {f['name']}:",
        block=True, end="end task"))
_reg(_c("receive", "Tasks", "Receive a parameter",
        [("name", "Parameter", "firstNumber")],
        lambda f: f"receive {f['name']}"))
_reg(_c("receive_default", "Tasks", "Receive a parameter with default",
        [("name", "Parameter", "secondNumber"), ("value", "Default", "0")],
        lambda f: f"receive {f['name']} with default value {f['value']}"))
_reg(_c("return", "Tasks", "Return a value",
        [("value", "Expression", "total", "expr")],
        lambda f: (f"return {f['value']}" if f.get("value") else "return")))
_reg(_c("call_task", "Tasks", "Call a task",
        [("name", "Task", "doWork"), ("args", "Arguments expression", "", "expr")],
        lambda f: f"call {f['name']}({f['args']})"))

_CTRL_COMPS = [
    ("add_label", "a label", "Label"),
    ("add_textbox", "a text box", "Text box"),
    ("add_textarea", "a text area", "Text area"),
    ("add_button", "a button", "Button"),
    ("add_checkbox", "a checkbox", "Check box"),
    ("add_dropdown", "a dropdown", "Drop down"),
    ("add_slider", "a slider", "Slider"),
    ("add_spinner", "a spinner", "Spinner"),
    ("add_progress", "a progress bar", "Progress bar"),
    ("add_list", "a list", "List"),
    ("add_listview", "a list view", "List view"),
    ("add_tree", "a tree", "Tree"),
    ("add_image", "an image", "Image"),
    ("add_codeeditor", "a code editor", "Code editor"),
    ("add_markdownviewer", "a markdown viewer", "Markdown viewer"),
    ("add_webview", "a web view", "Web view"),
]
for _cid, _phrase, _label in _CTRL_COMPS:
    _reg(_c(_cid, "Controls", "Add " + _label.lower(),
            [("name", "Name", "my" + _label.replace(" ", "")),
             ("target", "Window or layout", "mainCol"),
             ("align", "Alignment (left/right/center/top/bottom or blank)", "")],
            (lambda phrase: (lambda f:
                f"add {phrase} called {f['name']} to {f['target']}"
                + (f" aligned {f['align']}" if f["align"] else "")))(_phrase)))
_reg(_c("add_separator", "Controls", "Add a separator",
        [("target", "Window or layout", "mainCol"),
         ("align", "Alignment (or blank)", "")],
        lambda f: (f"add a separator to {f['target']}"
                   + (f" aligned {f['align']}" if f["align"] else ""))))
_reg(_c("add_heading", "Controls", "Add a heading",
        [("text", "Heading text", "Big title"),
         ("target", "Window or layout", "mainCol"),
         ("align", "Alignment (or blank)", "")],
        lambda f: (f'add a heading saying "{f["text"]}" to {f["target"]}'
                   + (f" aligned {f['align']}" if f["align"] else ""))))
_reg(_c("set_font", "Controls", "Set font",
        [("name", "Widget", "lblName"), ("font", "Font name", "Arial"),
         ("size", "Size (or blank)", "12"), ("style", "bold, italic (or blank)", "bold")],
        lambda f: (f'set {f["name"]} font to "{f["font"]}"'
                   + (f" size {f['size']}" if f["size"] else "")
                   + (f" {f['style']}" if f["style"] else ""))))
_reg(_c("set_caption", "Controls", "Set caption",
        [("name", "Widget", "lblName"),
         ("text", "Caption expression", '"Name :"', "expr")],
        lambda f: f"set {f['name']} caption to {f['text']}"))
_reg(_c("set_text", "Controls", "Set text",
        [("name", "Widget", "edtName"), ("text", "Expression", '""', "expr")],
        lambda f: f"set {f['name']} text to {f['text']}"))
_reg(_c("set_value", "Controls", "Set value",
        [("name", "Widget", "demoBar"), ("value", "Expression", "50", "expr")],
        lambda f: f"set {f['name']} value to {f['value']}"))
_reg(_c("set_items", "Controls", "Set items",
        [("name", "Widget", "fruitChoice"),
         ("items", "List expression", '["Apple", "Banana", "Cherry"]', "expr")],
        lambda f: f"set {f['name']} items to {f['items']}"))
_reg(_c("set_enabled", "Controls", "Enable or disable a widget",
        [("name", "Widget", "okBtn"), ("val", "true / false", "false")],
        lambda f: f"set {f['name']} enabled to {f['val']}"))
_reg(_c("set_text_aligned", "Controls", "Set text with alignment",
        [("name", "Widget", "totalBox"),
         ("text", "Text expression (blank = keep)", '""', "expr"),
         ("dir", "left / right / center", "right")],
        lambda f: (f"set {f['name']} text to"
                   + (f" {f['text']}" if f.get("text") else "")
                   + f" aligned {f['dir']}")))
_reg(_c("select_range", "Controls", "Editor: highlight a range",
        [("widget", "Editor", "currentEditor"), ("start", "From expression", "0", "expr"),
         ("end", "To expression", "10", "expr")],
        lambda f: f"select from {f['start']} to {f['end']} in {f['widget']}"))
_reg(_c("hide_widget", "Controls", "Hide a widget or layout",
        [("name", "Widget or layout", "nameBox")],
        lambda f: f"hide {f['name']}"))
_reg(_c("show_widget", "Controls", "Show a widget or layout again",
        [("name", "Widget or layout", "nameBox")],
        lambda f: f"show {f['name']}"))
_reg(_c("focus_widget", "Controls", "Focus a widget",
        [("name", "Widget", "nameBox")],
        lambda f: f"focus {f['name']}"))
_reg(_c("destroy_widget", "Controls", "Destroy a widget or layout",
        [("name", "Widget or layout", "oldPanel")],
        lambda f: f"destroy {f['name']}"))
_reg(_c("set_prop", "Controls", "Set a property",
        [("name", "Widget", "currentEditor"), ("prop", "Property", "theme"),
         ("value", "Value expression", '"dark"', "expr")],
        lambda f: f"set {f['name']} {f['prop']} to {f['value']}"))
_reg(_c("edit_op", "Controls", "Editor edit operation",
        [("op", "undo, redo, cut, copy, paste or select all", "undo"),
         ("widget", "Editor", "currentEditor")],
        lambda f: (f"select all in {f['widget']}" if f["op"] == "selectall"
                   else f"{f['op']} in {f['widget']}")))
_reg(_c("goto_line", "Controls", "Go to a line in an editor",
        [("line", "Line expression", "5", "expr"),
         ("control", "Editor", "currentEditor")],
        lambda f: f"go to line {f['line']} in {f['control']}"))
_reg(_c("lv_column", "Controls", "List view: add a column",
        [("label", "Caption", "Item"), ("lv", "List view", "priceList")],
        lambda f: f'add a column saying "{f["label"]}" to {f["lv"]}'))
_reg(_c("lv_column_width", "Controls", "List view: add a column with width",
        [("label", "Caption", "Item"), ("lv", "List view", "priceList"),
         ("w", "Width (pixels)", "170")],
        lambda f: f'add a column saying "{f["label"]}" to {f["lv"]} with width {f["w"]}'))
_reg(_c("lv_row", "Controls", "List view: add a row",
        [("values", "Values list expression", '["Apples", "1.20"]', "expr"),
         ("lv", "List view", "priceList")],
        lambda f: f"add a row with {f['values']} to {f['lv']}"))
_reg(_c("lv_colwidth", "Controls", "List view: set a column width",
        [("lv", "List view", "priceList"), ("label", "Column caption", "Price"),
         ("w", "Width (pixels)", "100")],
        lambda f: f'set {f["lv"]} "{f["label"]}" column width to {f["w"]}'))
_reg(_c("lv_gridlines", "Controls", "List view: grid lines on/off",
        [("lv", "List view", "priceList"), ("state", "on or off", "on")],
        lambda f: f"set {f['lv']} grid lines to {f['state']}"))
_reg(_c("tree_branch", "Controls", "Tree: add a branch",
        [("name", "Branch name", "fruitsBranch"),
         ("text", "Caption expression", '"Fruits"', "expr"),
         ("tree", "Tree or branch", "categoryTree")],
        lambda f: f"add a branch called {f['name']} saying {f['text']} to {f['tree']}"))
_reg(_c("tree_leaf", "Controls", "Tree: add a leaf",
        [("text", "Caption expression", '"Apple"', "expr"),
         ("branch", "Tree or branch", "fruitsBranch")],
        lambda f: f"add a leaf saying {f['text']} to {f['branch']}"))

_reg(_c("vlayout", "Layouts", "Create a vertical layout",
        [("name", "Layout name", "mainCol"), ("parent", "Window or layout", "mainWindow")],
        lambda f: (f"create a vertical layout called {f['name']}"
                   + (f" in {f['parent']}" if f["parent"] else ""))))
_reg(_c("hlayout", "Layouts", "Create a horizontal layout",
        [("name", "Layout name", "buttonCol"), ("parent", "Window or layout", "mainWindow")],
        lambda f: (f"create a horizontal layout called {f['name']}"
                   + (f" in {f['parent']}" if f["parent"] else ""))))
_reg(_c("gridlayout", "Layouts", "Create a grid layout",
        [("name", "Layout name", "formGrid"), ("parent", "Window or layout", "mainCol")],
        lambda f: (f"create a grid layout called {f['name']}"
                   + (f" in {f['parent']}" if f["parent"] else ""))))
_reg(_c("tablayout", "Layouts", "Create a tab layout",
        [("name", "Layout name", "mainTabs"), ("parent", "Window or layout", "mainCol")],
        lambda f: (f"create a tab layout called {f['name']}"
                   + (f" in {f['parent']}" if f["parent"] else ""))))
_reg(_c("add_tab", "Layouts", "Add a tab page",
        [("name", "Page name", "firstTab"), ("text", "Tab title", "First"),
         ("tabs", "Tab layout", "mainTabs")],
        lambda f: f'add a tab called {f["name"]} saying "{f["text"]}" to {f["tabs"]}'))
_reg(_c("remove_tab", "Layouts", "Remove a tab page",
        [("name", "Page name", "firstTab"), ("tabs", "Tab layout", "mainTabs")],
        lambda f: f"remove a tab called {f['name']} from {f['tabs']}"))

_reg(_c("when_clicked", "Events", "When a button is clicked",
        [("control", "Button", "btnHello")],
        lambda f: f"when {f['control']} is clicked:", block=True, end="end when"))
_reg(_c("when_changed", "Events", "When a control is changed",
        [("control", "Control", "nameBox")],
        lambda f: f"when {f['control']} is changed:", block=True, end="end when"))
_reg(_c("when_entered", "Events", "When text is entered",
        [("control", "Text box", "nameBox")],
        lambda f: f"when {f['control']} is entered:", block=True, end="end when"))
_reg(_c("when_closed", "Events", "When a window is closed",
        [("control", "Window", "mainWindow")],
        lambda f: f"when {f['control']} is closed:", block=True, end="end when"))
_reg(_c("when_event", "Events", "When a custom event fires",
        [("control", "Widget", "codeDemo"), ("event", "Event name", "caretmoved")],
        lambda f: f"when {f['control']} is {f['event']}:", block=True,
        end="end when"))

_reg(_c("menu", "Menus", "Add a menu",
        [("name", "Menu name", "fileMenu"),
         ("text", "Menu title expression", '"&File"', "expr")],
        lambda f: f"add a menu called {f['name']} saying {f['text']}"))
_reg(_c("menu_item", "Menus", "Add a menu item",
        [("text", "Item title expression", '"&Quit"', "expr"),
         ("menu", "Menu", "fileMenu"),
         ("shortcut", "Shortcut (or blank)", "Ctrl+Q")],
        lambda f: (f"add a menu item saying {f['text']}"
                   + (f' with shortcut "{f["shortcut"]}"' if f["shortcut"] else "")
                   + f" to {f['menu']}:"), block=True, end="end menu item"))
_reg(_c("menu_item_named", "Menus", "Add a named menu item",
        [("name", "Item name", "saveItem"),
         ("text", "Item title expression", '"&Save"', "expr"),
         ("menu", "Menu", "fileMenu"),
         ("shortcut", "Shortcut (or blank)", "")],
        lambda f: (f"add a menu item called {f['name']} saying {f['text']}"
                   + (f' with shortcut "{f["shortcut"]}"' if f["shortcut"] else "")
                   + f" to {f['menu']}:"), block=True, end="end menu item"))
_reg(_c("menu_item_checkable", "Menus", "Add a checkable menu item",
        [("name", "Item name", "wrapItem"),
         ("text", "Item title expression", '"&Wrap text"', "expr"),
         ("menu", "Menu", "viewMenu")],
        lambda f: (f"add a checkable menu item called {f['name']}"
                   f" saying {f['text']} to {f['menu']}:"), block=True,
        end="end menu item"))
_reg(_c("menu_set_checked", "Menus", "Check or uncheck a menu item",
        [("name", "Menu item", "wrapItem"), ("val", "true / false", "true")],
        lambda f: f"set {f['name']} checked to {f['val']}"))
_reg(_c("menu_set_enabled", "Menus", "Enable or disable a menu item",
        [("name", "Menu item", "saveItem"), ("val", "true / false", "false")],
        lambda f: f"set {f['name']} enabled to {f['val']}"))
_reg(_c("menu_checked", "Menus", "Read a checkable menu item's state",
        [("var", "Variable", "isWrapped"), ("name", "Menu item", "wrapItem")],
        lambda f: f'{f["var"]} = value in {f["name"]}'))
_reg(_c("menu_sub", "Menus", "Add a submenu",
        [("name", "Submenu name", "recentsMenu"),
         ("text", "Submenu title expression", '"&Recent files"', "expr"),
         ("menu", "Parent menu", "fileMenu")],
        lambda f: (f"add a submenu called {f['name']} saying {f['text']}"
                   f" to {f['menu']}")))
_reg(_c("menu_sep", "Menus", "Add a menu separator",
        [("menu", "Menu", "fileMenu")],
        lambda f: f"add a menu separator to {f['menu']}"))
_reg(_c("clear_menu", "Menus", "Clear a menu",
        [("name", "Menu", "recentsMenu")],
        lambda f: f"clear the menu {f['name']}"))
_reg(_c("menu_item_text", "Menus", "The clicked menu item's text",
        [("var", "Variable", "picked")],
        lambda f: f'{f["var"]} = the menu item text'))
_reg(_c("toolbar", "Menus", "Add a toolbar",
        [("name", "Toolbar name", "mainToolbar"), ("win", "Window", "mainWindow")],
        lambda f: f"add a toolbar called {f['name']} on {f['win']}"))
_reg(_c("tool", "Menus", "Add a toolbar tool",
        [("name", "Tool name", "infoTool"), ("text", "Label", "Info"),
         ("icon", "Icon (or blank)", "file"),
         ("shortcut", "Shortcut (or blank)", ""),
         ("toolbar", "Toolbar", "mainToolbar")],
        lambda f: (f'add a tool called {f["name"]} saying "{f["text"]}"'
                   + (f' with icon "{f["icon"]}"' if f["icon"] else "")
                   + (f' with shortcut "{f["shortcut"]}"' if f["shortcut"] else "")
                   + f" to {f['toolbar']}:"), block=True, end="end tool"))

RAW_COMP = _c("raw", "Raw", "Raw SEPL line", [("text", "SEPL line", "")],
              lambda f: f["text"])
COMPONENTS["raw"] = RAW_COMP

_reg(_c("window_icon", "Program", "Set the window icon (its)",
        [("path", "Icon path expression", '"app.ico"', "expr")],
        lambda f: f"set its icon to {f['path']}"))
_reg(_c("window_opacity", "Program", "Set the window opacity (its)",
        [("value", "0 to 255", "200")],
        lambda f: f"set its opacity to {f['value']}"))
_reg(_c("window_flag", "Program",
        "Set a window flag: resizable / on top / fullscreen",
        [("flag", "resizable, on top or fullscreen", "resizable"),
         ("val", "true or false", "true")],
        lambda f: f"set its {f['flag']} to {f['val']}"))
_reg(_c("window_minsize", "Program", "Set the window minimum size",
        [("w", "Width", "300"), ("h", "Height", "300")],
        lambda f: f"set its min size to {f['w']} by {f['h']}"))
_reg(_c("window_maxsize", "Program", "Set the window maximum size",
        [("w", "Width", "800"), ("h", "Height", "600")],
        lambda f: f"set its max size to {f['w']} by {f['h']}"))
_reg(_c("window_read", "Reads",
        "Read a window: position / size / maximized / minimized",
        [("kind", "position, size, maximized or minimized", "position"),
         ("win", "Window", "mainWindow"),
         ("var", "Into variable", "winInfo")],
        lambda f: f"{f['var']} = {f['kind']} in {f['win']}"))
_reg(_c("dialog_result", "Reads", "Read the dialog result",
        [("var", "Into variable", "dlgResult")],
        lambda f: f"{f['var']} = the dialog result"))
_reg(_c("mouse_position", "Reads", "Read the mouse position",
        [("var", "Into variable", "mousePos")],
        lambda f: f"{f['var']} = the mouse position"))
_reg(_c("clipboard_read", "Reads", "Read the clipboard",
        [("var", "Into variable", "clipText")],
        lambda f: f"{f['var']} = the clipboard"))
_reg(_c("clipboard_copy", "Reads", "Copy text to the clipboard",
        [("value", "Expression", '"hello"', "expr")],
        lambda f: f"copy {f['value']} to the clipboard"))
_reg(_c("item_count", "Reads", "Read the item count of a list",
        [("name", "List, drop down or list view", "colorList"),
         ("var", "Into variable", "n")],
        lambda f: f"{f['var']} = item count in {f['name']}"))
_reg(_c("selected_row", "Reads",
        "Read the selected row (all columns, or its number)",
        [("name", "List or list view", "priceList"),
         ("kind", "row or number", "row"),
         ("var", "Into variable", "picked")],
        lambda f: f"{f['var']} = selected {f['kind']} in {f['name']}"))
_reg(_c("status_field", "Reads", "Read a statusbar field",
        [("name", "Statusbar", "statusBar"), ("field", "Field number", "2"),
         ("var", "Into variable", "fieldText")],
        lambda f: f"{f['var']} = field {f['field']} of {f['name']}"))
_reg(_c("scroll_read", "Reads", "Read a scrollable layout's scroll position",
        [("name", "Scrollable layout", "scrollArea"),
         ("var", "Into variable", "scrollPos")],
        lambda f: f"{f['var']} = scroll in {f['name']}"))

_reg(_c("scrollable_layout", "Layouts", "Create a scrollable layout",
        [("name", "Layout name", "scrollArea"),
         ("parent", "Window or layout", "mainCol")],
        lambda f: f"create a scrollable layout called {f['name']}"
                  f" in {f['parent']}"))
_reg(_c("scroll_set", "Layouts", "Scroll a scrollable layout",
        [("name", "Scrollable layout", "scrollArea"), ("x", "X", "0"),
         ("y", "Y", "80")],
        lambda f: f"set the scroll of {f['name']} to {f['x']} by {f['y']}"))

_reg(_c("add_radiobutton", "Controls", "Add a radio button",
        [("name", "Name", "smallRadio"),
         ("text", "Label expression", '"Small"', "expr"),
         ("target", "Window or layout", "mainCol")],
        lambda f: (f"add a radio button called {f['name']}"
                   f" saying {f['text']} to {f['target']}")))
_reg(_c("add_tristate", "Controls", "Add a three state check box",
        [("name", "Name", "maybeBox"),
         ("target", "Window or layout", "mainCol")],
        lambda f: (f"add a three state checkbox called {f['name']}"
                   f" to {f['target']}")))
_reg(_c("add_datepicker", "Controls", "Add a date picker",
        [("name", "Name", "dueDate"),
         ("target", "Window or layout", "mainCol")],
        lambda f: f"add a date picker called {f['name']} to {f['target']}"))
_reg(_c("add_fontpicker", "Controls", "Add a font picker",
        [("name", "Name", "fontPick"),
         ("target", "Window or layout", "mainCol")],
        lambda f: f"add a font picker called {f['name']} to {f['target']}"))
_reg(_c("add_colorpicker", "Controls", "Add a color picker",
        [("name", "Name", "colorPick"),
         ("target", "Window or layout", "mainCol")],
        lambda f: f"add a color picker called {f['name']} to {f['target']}"))
_reg(_c("set_tooltip", "Controls", "Set a tooltip",
        [("name", "Widget, menu item or tool", "okBtn"),
         ("text", "Tooltip expression", '"click me"', "expr")],
        lambda f: f"set {f['name']} tooltip to {f['text']}"))
_reg(_c("set_editable", "Controls", "Set editable (read-only) state",
        [("name", "Widget", "notesBox"), ("val", "true or false", "false")],
        lambda f: f"set {f['name']} editable to {f['val']}"))
_reg(_c("scale_image", "Controls", "Scale an image",
        [("name", "Image widget", "demoPic"), ("w", "Width", "120"),
         ("h", "Height", "60")],
        lambda f: f"scale the image {f['name']} to {f['w']} by {f['h']}"))
_reg(_c("busy_cursor", "Controls",
        "Busy or normal cursor (true = busy)",
        [("val", "true or false", "true")],
        lambda f: ("show the busy cursor" if str(f["val"]).lower() == "true"
                   else "show the normal cursor")))
_reg(_c("focus_nav", "Controls", "Move the focus to the next/previous control",
        [("dir", "next or previous", "next"),
         ("win", "Window", "mainWindow")],
        lambda f: f"move to the {f['dir']} control in {f['win']}"))
_reg(_c("list_insert_at", "Controls", "Insert an item at a position",
        [("value", "Expression", '"Cyan"', "expr"),
         ("name", "List", "colorList"), ("pos", "Position (from 1)", "1")],
        lambda f: f"insert {f['value']} into {f['name']} at {f['pos']}"))
_reg(_c("list_remove_row", "Controls", "Remove a row or item",
        [("name", "List, drop down or list view", "colorList"),
         ("row", "Row number", "1")],
        lambda f: f"remove row {f['row']} from {f['name']}"))
_reg(_c("lv_set_row", "Controls", "Replace a list view row",
        [("name", "List view", "priceList"), ("row", "Row number", "1"),
         ("values", "Columns list", '["Milk", "2.50"]', "expr")],
        lambda f: f"set {f['name']} row {f['row']} to {f['values']}"))
_reg(_c("lv_sort", "Controls", "Sort a list view by a column",
        [("name", "List view", "priceList"), ("column", "Column number", "2")],
        lambda f: f"sort {f['name']} by column {f['column']}"))

_reg(_c("menu_item_radio", "Menus", "Add a radio menu item",
        [("name", "Name", "smallIconsItem"),
         ("text", "Label expression", '"&Small"', "expr"),
         ("menu", "Menu", "viewMenu")],
        lambda f: (f"add a radio menu item called {f['name']}"
                   f" saying {f['text']} to {f['menu']}:"),
        block=True, end="end menu item"))
_reg(_c("menu_item_remove", "Menus", "Remove a menu item",
        [("name", "Menu item", "goneItem")],
        lambda f: f"remove the menu item {f['name']}"))
_reg(_c("menu_item_rename", "Menus", "Rename a menu item",
        [("name", "Menu item", "wrapItem"),
         ("text", "New label expression", '"Wrap text"', "expr")],
        lambda f: f"set {f['name']} text to {f['text']}"))
_reg(_c("popup_menu", "Menus", "Show a menu at the mouse (popup)",
        [("menu", "Menu", "viewMenu")],
        lambda f: f"show the menu {f['menu']} at the mouse"))
_reg(_c("tool_tooltip", "Menus", "Set a toolbar tool's tooltip",
        [("name", "Tool", "saveTool"),
         ("text", "Tooltip expression", '"Saves the file"', "expr")],
        lambda f: f"set {f['name']} tooltip to {f['text']}"))

_reg(_c("when_bind", "Events", "Bind a widget to an event (shorthand)",
        [("control", "Widget", "okBtn"), ("event", "Event name", "clicked")],
        lambda f: f"bind {f['control']} to {f['event']}:", block=True,
        end="end when"))
_reg(_c("when_idle", "Events", "When the app is idle",
        [], lambda f: "when the app is idle:", block=True, end="end when"))
_reg(_c("when_dropped", "Events", "When files are dropped on a widget",
        [("control", "Window or widget", "mainWindow")],
        lambda f: f"when files are dropped on {f['control']}:", block=True,
        end="end when"))
_reg(_c("when_rightclicked", "Events", "When a widget is right-clicked",
        [("control", "Window or widget", "priceList")],
        lambda f: f"when {f['control']} is rightclicked:", block=True,
        end="end when"))

_reg(_c("timer_after", "Timers", "Run once after a delay",
        [("duration", "How long", "500"), ("unit", "milliseconds, seconds or minutes", "milliseconds")],
        lambda f: f"after {f['duration']} {f['unit']}:", block=True,
        end="end timer"))
_reg(_c("timer_every", "Timers", "Run again and again (named timer)",
        [("duration", "How long", "2"), ("unit", "milliseconds, seconds or minutes", "seconds"),
         ("name", "Timer name", "ticker")],
        lambda f: (f"every {f['duration']} {f['unit']}"
                   f" called {f['name']}:"), block=True, end="end timer"))
_reg(_c("timer_stop", "Timers", "Stop a named timer",
        [("name", "Timer name", "ticker")],
        lambda f: f"stop the timer {f['name']}"))

_reg(_c("open_database", "Database", "Open a database",
        [("path", "File path expression", '"school.db"', "expr"),
         ("name", "Into variable (or blank for 'as' form)", "schoolDatabase")],
        lambda f: (f"open the database {f['path']} as {f['name']}"
                   if f.get("name")
                   else f"open the database {f['path']}")))
_reg(_c("create_table", "Database", "Create a table (columns inside)",
        [("name", "Table name", "students"), ("db", "Database variable", "schoolDatabase")],
        lambda f: f"create a table called {f['name']} in {f['db']}:",
        block=True, end="end table"))
_reg(_c("add_column", "Database", "Add a column (inside create table)",
        [("type", "text, integer, decimal, boolean or date", "text"),
         ("name", "Column name", "studentName"),
         ("primary", "Mark as the primary key (true/false)", "false")],
        lambda f: (f"add a {f['type']} column called {f['name']}"
                   + (" as the primary key"
                      if str(f["primary"]).lower() == "true" else ""))))
_reg(_c("add_record", "Database", "Add a record",
        [("table", "Table", "students"), ("db", "Database variable", "schoolDatabase"),
         ("fields", "field = value, ...", 'studentName = "Anika", studentAge = 10', "expr")],
        lambda f: (f"add a new record to {f['table']} in {f['db']} with"
                   f" {f['fields']}")))
_reg(_c("find_records", "Database", "Find records",
        [("var", "Into variable", "queryResult"), ("table", "Table", "students"),
         ("db", "Database variable", "schoolDatabase"),
         ("where", "Where condition (or blank for all)", "studentAge > 10", "expr")],
        lambda f: (f"{f['var']} = find all records in {f['table']}"
                   f" in {f['db']}"
                   + (f" where {f['where']}" if f["where"] else ""))))
_reg(_c("query_db", "Database", "Run SQL with ? parameters",
        [("var", "Into variable (or blank to use queryResult)", "found"),
         ("db", "Database variable", "schoolDatabase"),
         ("sql", "SQL text", '"SELECT * FROM students WHERE studentAge > ?"', "expr"),
         ("params", "Parameters list", "[10]", "expr")],
        lambda f: (f"query {f['db']} with {f['sql']} parameters {f['params']}"
                   if not f.get("var")
                   else f"{f['var']} = query {f['db']} with {f['sql']}"
                        f" parameters {f['params']}")))
_reg(_c("update_records", "Database", "Update records (set + where inside)",
        [("table", "Table", "students"), ("db", "Database variable", "schoolDatabase"),
         ("all", "All records (true/false)", "false")],
        lambda f: (f"update all records in {f['table']} in {f['db']}:"
                   if str(f.get("all")).lower() == "true"
                   else f"update {f['table']} in {f['db']}:"),
        block=True, end="end update"))
_reg(_c("update_set", "Database", "Set inside update (with where)",
        [("assign", "column = value", "studentAge = 11", "expr"),
         ("where", "Where condition (or blank with 'all records')", 'studentName == "Anika"', "expr")],
        lambda f: (f"set {f['assign']} where {f['where']}"
                   if f.get("where")
                   else f"set {f['assign']}")))
_reg(_c("delete_records", "Database", "Delete records",
        [("table", "Table", "students"), ("db", "Database variable", "schoolDatabase"),
         ("where", "Where condition (or blank for 'all records')", 'studentName == "Anika"', "expr")],
        lambda f: (f"delete all records from {f['table']} in {f['db']}"
                   if not f.get("where")
                   else (f"delete records from {f['table']} in {f['db']}"
                         f" where {f['where']}"))))
_reg(_c("close_database", "Database", "Close a database",
        [("name", "Database variable", "schoolDatabase")],
        lambda f: f"close the database {f['name']}"))



# --------------------------------------------------------------------------
# Step model and code generation
# --------------------------------------------------------------------------

class Step:
    def __init__(self, comp, fields=None, text="", children=None):
        self.comp = comp
        self.fields = dict(fields or {})
        self.text = text
        self.children = children if children is not None else []


def _gen_block_body(children, indent):
    lines = []
    for child in children:
        lines.extend(gen_step(child, indent))
    return lines, False


def gen_step(step, indent=0):
    pad = "    " * indent
    if step.comp == "raw":
        out = [pad + step.text] if step.text.strip() else [""]
        for child in step.children:
            out.extend(gen_step(child, indent + 1))
        return out
    comp = COMPONENTS.get(step.comp)
    if comp is None:
        return [pad + step.text] if step.text.strip() else []
    if step.comp == "if":
        lines = [pad + comp["gen"](step.fields)]
        segment = []
        for child in step.children + [None]:
            if child is not None and child.comp not in ("otherwise",
                                                        "otherwise_if"):
                segment.append(child)
                continue
            for c in segment:
                lines.extend(gen_step(c, indent + 1))
            segment = []
            if child is None:
                break
            if child.comp == "otherwise":
                lines.append(pad + "otherwise:")
            else:
                lines.append(pad + "otherwise if " + child.text + ":")
        return lines
    lines = [pad + comp["gen"](step.fields)]
    if comp["block"]:
        for child in step.children:
            lines.extend(gen_step(child, indent + 1))
    return lines


def steps_to_code(steps):
    out = []
    for st in steps:
        out.extend(gen_step(st, 0))
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------
# Importing an existing .se file into steps
# --------------------------------------------------------------------------

def expr_text(node):
    if node is None:
        return None
    cls = type(node).__name__
    try:
        if cls == "Literal":
            v = node.value
            if isinstance(v, str):
                return '"' + v.replace('\\', '\\\\').replace('"', '\\"') + '"'
            if v is True:
                return "true"
            if v is False:
                return "false"
            if isinstance(v, float) and ("e" in str(v) or "E" in str(v)):
                text = f"{v:.20f}".rstrip("0")
                return text + "0" if text.endswith(".") else text
            return str(v)
        if cls == "Identifier":
            return node.name
        if cls == "BinOp":
            l, r = expr_text(node.left), expr_text(node.right)
            if l is None or r is None:
                return None
            return f"{l} {node.op} {r}"
        if cls == "UnaryOp":
            v = expr_text(node.operand)
            if v is None:
                return None
            return f"not {v}" if node.op == "not" else f"{node.op}{v}"
        if cls == "ListLiteral":
            parts = [expr_text(i) for i in node.items]
            if any(p is None for p in parts):
                return None
            return "[" + ", ".join(parts) + "]"
        if cls == "ListAccess":
            o, i = expr_text(node.target), expr_text(node.index)
            if o is None or i is None:
                return None
            return f"item {i} in {o}"
        if cls == "ReadControlText":
            return f"text in {node.control}"
        if cls == "ReadControlValue":
            return f"value in {node.control}"
        if cls == "ReadSelection":
            return f"selection in {node.control}"
        if cls == "IndexGet":
            o, i = expr_text(node.target), expr_text(node.index)
            if o is None or i is None:
                return None
            return f"{o}[{i}]"
        if cls == "ReadWindowInfo":
            if node.which == "scroll":
                return f"scroll in {node.target}"
            return f"{node.which} in {node.target}"
        if cls == "ReadWindowState":
            return f"{node.which} in {node.target}"
        if cls == "ReadItemCount":
            return f"item count in {node.target}"
        if cls == "ReadSelectedRow":
            return f"selected {node.which} in {node.target}"
        if cls == "ReadStatusField":
            f = expr_text(node.field)
            if f is None:
                return None
            return f"field {f} of {node.target}"
        if cls == "ReadClipboard":
            return "the clipboard"
        if cls == "ReadMousePosition":
            return "the mouse position"
        if cls == "ReadDialogResult":
            return "the dialog result"
        if cls == "ReadDroppedFiles":
            return "the dropped files"
        if cls == "AttributeAccess":
            parts = []
            obj = node
            while type(obj).__name__ == "AttributeAccess":
                parts.append(obj.attr)
                obj = obj.obj
            base = expr_text(obj)
            if base is None:
                return None
            return base + "".join("." + p for p in reversed(parts))
        if cls == "MethodCall":
            o = expr_text(node.obj)
            if o is None or getattr(node, "kwargs", None):
                return None
            args = [expr_text(a) for a in node.args]
            if any(a is None for a in args):
                return None
            return (o + "." + node.method + "(" + ", ".join(args) + ")")
        if cls in ("DictContains", "DictHasKey"):
            key = expr_text(node.key)
            if key is None:
                return None
            return f"{node.dict_var} has key {key}"
        if cls == "FindAll":
            return f"find all records in {node.table} in {node.database}"
        if cls == "FindRecords":
            cond = expr_text(node.cond) if node.cond is not None else ""
            base = f"find all records in {node.table} in {node.database}"
            return base + (f" where {cond}" if cond else "")
        if cls == "ParameterisedQuery":
            sql = expr_text(node.sql)
            params = expr_text_list(node.params)
            if sql is None or params is None:
                return None
            return (f"query {node.database} with {sql}"
                    f" parameters {params}")
        if cls == "ReadCaret":
            return f"caret {node.part} in {node.control}"
        if cls == "FileExists":
            p = expr_text(node.path)
            if p is None:
                return None
            return f"the file {p} exists"
        if cls == "FileRead":
            p = expr_text(node.path)
            if p is None:
                return None
            return f"read the file {p}"
        if cls == "CallExpr":
            if getattr(node, "kwargs", None):
                return None
            parts = [expr_text(a) for a in node.args]
            if any(p is None for p in parts):
                return None
            prefix = f"{node.module}." if getattr(node, "module", None) else ""
            return f"{prefix}{node.name}({', '.join(parts)})"
        if cls == "Convert":
            v = expr_text(node.value)
            if v is None:
                return None
            return f"convert {v} to {node.target_type}"
    except Exception:
        return None
    return None


def _src_line(lines, lineno):
    if 1 <= lineno <= len(lines):
        return lines[lineno - 1].strip()
    return ""


def _raw_step_for(node, lines):
    return Step("raw", text=_src_line(lines, getattr(node, "line", 1)))


_IMPORT_STATE = {"pos": 0}


def _collect_pending(before_line, lines):
    """Comment and blank lines just above the given source line."""
    out = []
    pos = _IMPORT_STATE["pos"]
    end = min(before_line - 1, len(lines)) if before_line else len(lines)
    k = end - 1
    while k >= pos:
        text = lines[k].strip()
        if text == "" or text.startswith("#") \
                or text.lower().startswith("note that"):
            out.append(text)
            k -= 1
            continue
        break
    out.reverse()
    _IMPORT_STATE["pos"] = k + 1
    collapsed = []
    for text in out:
        if text == "" and collapsed and collapsed[-1] == "":
            continue
        collapsed.append(text)
    return collapsed


def _flush_trailing(lines):
    """Comments and blanks after the last statement (top level only)."""
    out = []
    pos = _IMPORT_STATE["pos"]
    for i in range(pos, len(lines)):
        text = lines[i].strip()
        if text == "" or text.startswith("#") \
                or text.lower().startswith("note that"):
            out.append(text)
        else:
            return []
    _IMPORT_STATE["pos"] = len(lines)
    collapsed = []
    for text in out:
        if text == "" and collapsed and collapsed[-1] == "":
            continue
        collapsed.append(text)
    while collapsed and collapsed[-1] == "":
        collapsed.pop()
    return collapsed


def _stmts_to_steps(stmts, lines):
    out = []
    for node in stmts:
        for text in _collect_pending(getattr(node, "line", None), lines):
            out.append(Step("raw", text=text))
        steps = _node_to_steps(node, lines)
        out.extend(steps)
    return out


def _if_fallback(node, lines):
    fb = Step("raw", text=_src_line(lines, node.line))
    _cond, body = node.branches[0]
    fb.children.extend(_stmts_to_steps(body, lines))
    for cond, body in node.branches[1:]:
        header = Step("raw", text=_src_line(lines, getattr(cond, "line", 1)))
        fb.children.append(header)
        fb.children.extend(_stmts_to_steps(body, lines))
    if node.otherwise is not None:
        fb.children.append(Step("raw", text="otherwise:"))
        fb.children.extend(_stmts_to_steps(node.otherwise, lines))
    return [fb]


def _node_to_steps(node, lines):
    cls = type(node).__name__
    handler = _IMPORTERS.get(cls)
    if handler is not None:
        result = handler(node, lines)
        if result is not None:
            if isinstance(result, Step):
                return [result]
            return list(result)
    if cls == "If":
        return _if_fallback(node, lines)
    fallback = _raw_step_for(node, lines)
    for value in vars(node).values() if hasattr(node, "__dataclass_fields__") \
            else []:
        if isinstance(value, list) and value \
                and all(isinstance(n, sepl.Node) for n in value):
            fallback.children.extend(_stmts_to_steps(value, lines))
    return [fallback]


def _blk(comp, fields, body, lines):
    return Step(comp, fields, children=_stmts_to_steps(body, lines))


def _imp_say(node, lines):
    text = expr_text(node.value)
    if text is None:
        return None
    ending = expr_text(node.ending) if node.ending is not None else None
    color = node.color
    if color is None and getattr(node, "color_expr", None) is not None:
        color = expr_text(node.color_expr)
    if color:
        fields = {"text": text, "color": color}
        if ending is not None:
            fields["end"] = ending
        return Step("say_color", fields)
    fields = {"text": text}
    if ending is not None:
        fields["end"] = ending
    return Step("say", fields)


def _imp_assign(node, lines):
    target = node.target
    if isinstance(target, sepl.Identifier):
        name = target.name
    elif isinstance(target, str):
        name = target
    else:
        return None
    vkind = type(node.value).__name__
    if vkind in ("YesNoCancelDialog", "OkCancelDialog", "RetryCancelDialog"):
        kind = {"YesNoCancelDialog": "yesnocancel", "OkCancelDialog": "okcancel",
                "RetryCancelDialog": "retrycancel"}[vkind]
        prompt = expr_text(node.value.prompt)
        if prompt is None:
            return None
        return Step("ask_dialog", {"var": name, "kind": kind, "prompt": prompt})
    if vkind in ("FileOpenDialog", "FileSaveDialog"):
        kind = "open" if vkind == "FileOpenDialog" else "save"
        return Step("file_dialog", {"var": name, "kind": kind})
    if vkind == "MenuLabelText":
        return Step("menu_item_text", {"var": name})
    value = expr_text(node.value)
    if value is None:
        return None
    return Step("assign", {"name": name, "value": value})


def _imp_ask(node, lines):
    prompt = expr_text(node.prompt)
    if prompt is None:
        return None
    var = node.target_var or "answer"
    if node.typed == "number":
        return Step("ask_number", {"var": var, "prompt": prompt})
    return Step("ask_text", {"var": var, "prompt": prompt})


def _imp_list_add(node, lines):
    value = expr_text(node.value)
    if value is None:
        return None
    return Step("list_add", {"value": value, "name": node.list_var})


def _imp_list_set_item(node, lines):
    index = expr_text(node.index)
    value = expr_text(node.value)
    if index is None or value is None:
        return None
    return Step("list_set_item", {"name": node.list_var, "index": index,
                                  "value": value})


def _imp_file_write(node, lines):
    value = expr_text(node.value)
    path = expr_text(node.path)
    if value is None or path is None:
        return None
    return Step("write_file", {"value": value, "path": path})


def _imp_file_append(node, lines):
    value = expr_text(node.value)
    path = expr_text(node.path)
    if value is None or path is None:
        return None
    return Step("append_file", {"value": value, "path": path})


def _imp_goto_line(node, lines):
    line = expr_text(node.line_node)
    if line is None:
        return None
    return Step("goto_line", {"line": line, "control": node.control})


def _imp_menu_clear(node, lines):
    return Step("clear_menu", {"name": node.menu})


def _imp_autofit(node, lines):
    if not node.window:
        return None
    return Step("autofit", {"win": node.window})


def _imp_edit_op(node, lines):
    return Step("edit_op", {"op": node.op, "widget": node.widget})


def _imp_if(node, lines):
    cond, body = node.branches[0]
    cond_text = expr_text(cond)
    if cond_text is None:
        return None
    step = _blk("if", {"cond": cond_text}, list(body), lines)
    for branch_cond, branch_body in node.branches[1:]:
        branch_text = expr_text(branch_cond)
        if branch_text is None:
            return None
        step.children.append(Step("otherwise_if", text=branch_text))
        step.children.extend(_stmts_to_steps(branch_body, lines))
    if node.otherwise is not None:
        step.children.append(Step("otherwise"))
        step.children.extend(_stmts_to_steps(node.otherwise, lines))
    return step


def _imp_repeat_times(node, lines):
    count = expr_text(node.count)
    if count is None:
        return None
    return _blk("repeat_times", {"count": count}, node.body, lines)


def _imp_repeat_while(node, lines):
    cond = expr_text(node.condition)
    if cond is None:
        return None
    return _blk("repeat_while", {"cond": cond}, node.body, lines)


def _imp_repeat_until(node, lines):
    cond = expr_text(node.condition)
    if cond is None:
        return None
    return _blk("repeat_until", {"cond": cond}, node.body, lines)


def _imp_for_each(node, lines):
    coll = expr_text(node.collection)
    if coll is None:
        return None
    return _blk("for_each", {"var": node.var, "collection": coll},
                node.body, lines)


def _imp_task_def(node, lines):
    step = Step("task_def", {"name": node.name})
    for pname, pdefault in node.params:
        if pdefault is None:
            step.children.append(Step("receive", {"name": pname}))
        else:
            dv = expr_text(pdefault)
            if dv is None:
                return None
            step.children.append(
                Step("receive_default", {"name": pname, "value": dv}))
    step.children.extend(_stmts_to_steps(node.body, lines))
    return step


def _imp_return(node, lines):
    if node.value is None:
        return Step("return", {"value": ""})
    value = expr_text(node.value)
    if value is None:
        return None
    return Step("return", {"value": value})


def _imp_call_expr(node, lines):
    if node.module is None and not node.kwargs:
        args = [expr_text(a) for a in node.args]
        if all(a is not None for a in args):
            return Step("call_task",
                        {"name": node.name, "args": ", ".join(args)})
    text = _src_line(lines, getattr(node, "line", 1))
    return Step("raw", text=text) if text else None


def _imp_call_statement(node, lines):
    call = node.call
    if type(call).__name__ != "CallExpr":
        return None
    if call.module is None and not call.kwargs:
        args = [expr_text(a) for a in call.args]
        if all(a is not None for a in args):
            return Step("call_task",
                        {"name": call.name, "args": ", ".join(args)})
    text = _src_line(lines, getattr(node, "line", 1))
    return Step("raw", text=text) if text else None


def _imp_set_window_property(node, lines):
    if node.window != "__current__":
        return None
    if node.prop == "title":
        v = node.value
        if type(v).__name__ == "Literal" and isinstance(v.value, str):
            return Step("window_title",
                        {"text": '"' + v.value.replace('\\', '\\\\')
                         .replace('"', '\\"') + '"'})
        text = expr_text(v)
        if text is None:
            return None
        return Step("window_title", {"text": text})
    if node.prop == "size":
        w, h = node.value
        wv = expr_text(w) if isinstance(w, sepl.Node) else str(w)
        hv = expr_text(h) if isinstance(h, sepl.Node) else str(h)
        if wv is None or hv is None:
            return None
        return Step("window_size", {"w": wv, "h": hv})
    return None


def _imp_msgbox(node, lines):
    text = expr_text(node.message)
    if text is None:
        return None
    comp = {"info": "show_info", "warning": "show_warning",
            "error": "show_error"}.get(node.kind)
    if comp is None:
        return None
    article = "an" if node.kind in ("info", "error") else "a"
    if _src_line(lines, getattr(node, "line", 1)).strip() != \
            f"show {article} {node.kind} saying {text}":
        return None
    return Step(comp, {"text": text})


_ADD_PHRASES = {
    "label": "add_label", "textbox": "add_textbox", "textarea": "add_textarea",
    "button": "add_button", "checkbox": "add_checkbox",
    "dropdown": "add_dropdown", "slider": "add_slider",
    "spinner": "add_spinner", "progressbar": "add_progress",
    "listbox": "add_list", "listview": "add_listview", "tree": "add_tree",
    "image": "add_image", "codeeditor": "add_codeeditor",
    "markdownviewer": "add_markdownviewer", "webview": "add_webview",
}


def _imp_add_control(node, lines):
    if node.control_type == "separator":
        return Step("add_separator", {"target": node.window_or_layout,
                                      "align": node.align or ""})
    if node.control_type == "tab":
        text = node.text or node.name
        return Step("add_tab", {"name": node.name, "text": text,
                                "tabs": node.window_or_layout})
    if node.control_type == "heading":
        text = node.text or ""
        return Step("add_heading", {"text": text,
                                    "target": node.window_or_layout,
                                    "align": node.align or ""})
    cid = _ADD_PHRASES.get(node.control_type)
    if cid is None or not node.name:
        return None
    steps = [Step(cid, {"name": node.name,
                        "target": node.window_or_layout,
                        "align": node.align or ""})]
    if node.control_type == "checkbox" and node.text:
        steps.append(Step("set_caption", {"name": node.name,
                                          "text": '"' + node.text
                                          .replace('\\', '\\\\')
                                          .replace('"', '\\"') + '"'}))
    return steps


_PROP_COMPS = {
    "caption": ("set_caption", "text"),
    "label": ("set_caption", "text"),
    "text": ("set_text", "text"),
    "value": ("set_value", "value"),
    "items": ("set_items", "items"),
}


def _imp_set_control_property(node, lines):
    if node.prop == "gridlines":
        state = "on" if bool(node.value) else "off"
        return Step("lv_gridlines", {"lv": node.control, "state": state})
    if node.prop == "text" and getattr(node, "align", None):
        text = expr_text(node.value)
        if text is None:
            return None
        return Step("set_text_aligned", {"name": node.control,
                                         "text": text,
                                         "dir": node.align})
    if node.prop == "text-alignment":
        return Step("set_text_aligned", {"name": node.control, "text": "",
                                         "dir": node.align or
                                         (expr_text(node.value) or "")})
    if node.prop == "tooltip":
        value = expr_text(node.value)
        if value is None:
            return None
        return Step("set_tooltip", {"name": node.control, "text": value})
    if node.prop == "editable":
        value = expr_text(node.value)
        if value is None:
            return None
        return Step("set_editable", {"name": node.control, "val": value})
    if node.prop in ("checked", "enabled"):
        value = expr_text(node.value)
        if value is None:
            return None
        cid = "menu_set_checked" if node.prop == "checked" else "set_enabled"
        return Step(cid, {"name": node.control, "val": value})
    entry = _PROP_COMPS.get(node.prop)
    if entry is None:
        value = expr_text(node.value)
        if value is None:
            return None
        return Step("set_prop", {"name": node.control, "prop": node.prop,
                                 "value": value})
    cid, field = entry
    v = node.value
    if type(v).__name__ == "Literal":
        val = v.value
        if cid in ("set_caption", "set_text") and not isinstance(val, str):
            return None
        if cid == "set_items":
            if isinstance(val, str):
                text = '["' + val + '"]'
            else:
                items = expr_text(v)
                if items is None:
                    return None
                text = items
            return Step(cid, {"name": node.control, "items": text})
        if isinstance(val, str):
            if cid in ("set_caption", "set_text", "set_value"):
                return Step(cid, {"name": node.control,
                                  field: '"' + val.replace('\\', '\\\\')
                                  .replace('"', '\\"') + '"'})
            return Step(cid, {"name": node.control, field: val})
        text = expr_text(v)
        if text is None:
            return None
        return Step(cid, {"name": node.control, field: text})
    text = expr_text(v)
    if text is None:
        return None
    return Step(cid, {"name": node.control, field: text})


def _imp_set_widget_font(node, lines):
    size = expr_text(node.size) if isinstance(node.size, sepl.Node) else (
        str(node.size) if node.size is not None else "")
    if size is None:
        return None
    return Step("set_font", {"name": node.widget, "font": node.font_name,
                             "size": size,
                             "style": ("bold italic"
                                       if node.bold and node.italic
                                       else "bold" if node.bold
                                       else "italic" if node.italic
                                       else "")})


def _imp_list_set_col_width(node, lines):
    w = expr_text(node.width)
    if w is None:
        return None
    return Step("lv_colwidth", {"lv": node.target, "label": node.label,
                                "w": w})


def _imp_create_layout(node, lines):
    cid = {"vertical": "vlayout", "horizontal": "hlayout", "grid": "gridlayout",
           "tab": "tablayout", "scrollable": "scrollable_layout"}.get(node.layout_type)
    if cid is None:
        return None
    return Step(cid, {"name": node.name, "parent": node.parent or ""})


def _imp_remove_tab(node, lines):
    return Step("remove_tab", {"name": node.name, "tabs": node.notebook})


def _imp_create_statusbar(node, lines):
    win = node.window or "mainWindow"
    fields = str(node.fields) if getattr(node, "fields", 1)         and node.fields > 1 else ""
    return Step("statusbar", {"name": node.name, "win": win,
                              "fields": fields})


def _imp_set_status_field(node, lines):
    value = expr_text(node.value)
    if value is None:
        return None
    if getattr(node, "field", 1) and node.field > 1:
        value += f" in field {node.field}"
    return Step("statusbar_text", {"name": node.control, "text": value})


def _imp_menu_create(node, lines):
    label = node.label
    if label is None:
        label = node.name
    if isinstance(label, str):
        label = '"' + label.replace('\\', '\\\\') \
            .replace('"', '\\"') + '"'
    else:
        label = expr_text(label)
        if label is None:
            return None
    return Step("menu", {"name": node.name, "text": label})


def _imp_add_submenu(node, lines):
    label = node.label
    if isinstance(label, str):
        label = '"' + label.replace('\\', '\\\\') \
            .replace('"', '\\"') + '"'
    else:
        label = expr_text(label)
        if label is None:
            return None
    return Step("menu_sub", {"name": node.name, "text": label,
                             "menu": node.menu})


def _imp_menu_separator(node, lines):
    return Step("menu_sep", {"menu": node.menu})


def _imp_create_toolbar(node, lines):
    return Step("toolbar", {"name": node.name,
                            "win": node.window or "mainWindow"})


def _imp_add_tool(node, lines):
    return _blk("tool", {"name": node.name, "text": node.label or "",
                         "icon": node.icon or "",
                         "shortcut": node.shortcut or "",
                         "toolbar": node.toolbar}, node.body, lines)


def _imp_menu_item(node, lines):
    label = node.label
    if not isinstance(label, str):
        label = expr_text(label)
        if label is None:
            return None
    else:
        label = '"' + label.replace('\\', '\\\\') \
            .replace('"', '\\"') + '"'
    if getattr(node, "name", ""):
        cid = ("menu_item_radio" if getattr(node, "radio", False)
               else "menu_item_checkable"
               if getattr(node, "checkable", False)
               else "menu_item_named")
        return Step(cid, {"name": node.name, "text": label,
                          "menu": node.menu,
                          "shortcut": node.shortcut or ""},
                    children=_stmts_to_steps(node.body, lines))
    return Step("menu_item", {"text": label, "menu": node.menu,
                              "shortcut": node.shortcut or ""},
                children=_stmts_to_steps(node.body, lines))


def _imp_list_add_column(node, lines):
    if node.width is not None:
        w = expr_text(node.width)
        if w is None:
            return None
        return Step("lv_column_width", {"label": node.label,
                                        "lv": node.target, "w": w})
    return Step("lv_column", {"label": node.label, "lv": node.target})


def _imp_list_add_row(node, lines):
    values = expr_text(node.values)
    if values is None:
        return None
    return Step("lv_row", {"values": values, "lv": node.target})


def _imp_tree_add_branch(node, lines):
    label = expr_text(node.label)
    if label is None:
        return None
    name = node.name or ""
    if not name:
        return Step("raw",
                    text=f'add a branch saying {label} to {node.target}')
    return Step("tree_branch", {"name": name, "text": label,
                                "tree": node.target})


def _imp_tree_add_leaf(node, lines):
    label = expr_text(node.label)
    if label is None:
        return None
    return Step("tree_leaf", {"text": label, "branch": node.target})


def _imp_bind_event(node, lines):
    cmap = {"clicked": "when_clicked", "changed": "when_changed",
            "entered": "when_entered", "closed": "when_closed"}
    if node.event == "idle":
        return _blk("when_idle", {}, node.body, lines)
    cid = cmap.get(node.event)
    if cid is None:
        if node.event not in ("caretmoved", "textchanged", "keypressed",
                              "resized", "selected", "rightclicked",
                              "activated", "deactivated", "minimized",
                              "restored", "expanded", "collapsed",
                              "hovered", "unhovered", "hover",
                              "doubleclicked", "focused", "unfocused"):
            return None
        if node.event == "rightclicked":
            cid = "when_rightclicked"
        else:
            cid = "when_event"
    fields = {"control": node.widget}
    if cid == "when_event":
        fields["event"] = node.event
    return _blk(cid, fields, node.body, lines)


def _imp_when_clicked(node, lines):
    return _blk("when_clicked", {"control": node.control}, node.body, lines)


def _imp_when_changed(node, lines):
    return _blk("when_changed", {"control": node.control}, node.body, lines)


def _imp_when_entered(node, lines):
    return _blk("when_entered", {"control": node.control}, node.body, lines)


def _imp_run_event_loop(node, lines):
    return Step("run_loop", {})


def _imp_show_window(node, lines):
    if getattr(node, "modal", False):
        return Step("show_dialog", {"win": node.name})
    return Step("show_window", {"win": node.name})


def _imp_create_window(node, lines):
    if getattr(node, "is_dialog", False):
        return Step("create_dialog", {"name": node.name})
    return Step("new_window", {"name": node.name})


def _imp_close_window(node, lines):
    return Step("close_window", {"win": node.name})


def _imp_center_window(node, lines):
    return Step("center_window", {"win": node.name})


def _imp_hide_control(node, lines):
    return Step("hide_widget", {"name": node.name})


def _imp_focus_control(node, lines):
    return Step("focus_widget", {"name": node.name})


def _imp_destroy_control(node, lines):
    return Step("destroy_widget", {"name": node.name})


def _imp_window_state(node, lines):
    cid = {"maximize": "maximize_window", "minimize": "minimize_window",
           "restore": "restore_window"}.get(node.action)
    if cid is None:
        return None
    return Step(cid, {"win": node.name})



def _duration_fields(node):
    value = getattr(node, "value", None)
    inner = getattr(value, "value", None)
    if not (isinstance(inner, tuple) and len(inner) == 3):
        return None
    dur = expr_text(inner[1])
    if dur is None:
        return None
    unit = {1: "milliseconds", 1000: "seconds",
            60000: "minutes"}.get(inner[2], "milliseconds")
    return {"duration": dur, "unit": unit}


def _imp_timer_after(node, lines):
    fields = _duration_fields(node)
    if fields is None:
        return None
    return _blk("timer_after", fields, node.body, lines)


def _imp_timer_every(node, lines):
    fields = _duration_fields(node)
    if fields is None:
        return None
    fields["name"] = node.name or ""
    return _blk("timer_every", fields, node.body, lines)


def _imp_stop_timer(node, lines):
    return Step("timer_stop", {"name": node.name})


def _imp_busy_cursor(node, lines):
    return Step("busy_cursor", {"val": "true" if node.busy else "false"})


def _imp_clipboard_copy(node, lines):
    value = expr_text(node.value)
    if value is None:
        return None
    return Step("clipboard_copy", {"value": value})


def _imp_lv_set_row(node, lines):
    row = expr_text(node.row)
    values = expr_text(node.values)
    if row is None or values is None:
        return None
    return Step("lv_set_row", {"name": node.target, "row": row,
                               "values": values})


def _imp_list_remove_row(node, lines):
    row = expr_text(node.row)
    if row is None:
        return None
    return Step("list_remove_row", {"name": node.target, "row": row})


def _imp_list_insert_at(node, lines):
    value = expr_text(node.value)
    pos = expr_text(node.pos)
    if value is None or pos is None:
        return None
    return Step("list_insert_at", {"value": value, "name": node.target,
                                   "pos": pos})


def _imp_lv_sort(node, lines):
    column = expr_text(node.column)
    if column is None:
        return None
    return Step("lv_sort", {"name": node.target, "column": column})


def _imp_menu_item_remove(node, lines):
    return Step("menu_item_remove", {"name": node.name})


def _imp_scroll_set(node, lines):
    x, y = expr_text(node.x), expr_text(node.y)
    if x is None or y is None:
        return None
    return Step("scroll_set", {"name": node.target, "x": x, "y": y})


def _imp_scale_image(node, lines):
    w, h = expr_text(node.w), expr_text(node.h)
    if w is None or h is None:
        return None
    return Step("scale_image", {"name": node.name, "w": w, "h": h})


def _imp_focus_nav(node, lines):
    return Step("focus_nav", {"dir": "next" if node.forward else "previous",
                              "win": node.window})


def _imp_when_dropped(node, lines):
    return _blk("when_dropped", {"control": node.widget}, node.body, lines)


def _imp_popup_menu(node, lines):
    return Step("popup_menu", {"menu": node.menu})


def _imp_open_database(node, lines):
    path = expr_text(node.path)
    if path is None:
        return None
    return Step("open_database", {"path": path,
                                  "name": node.var_name or ""})


def _imp_create_table(node, lines):
    fields = {"name": node.name, "db": node.database}
    step = Step("create_table", fields)
    for coltype, colname in node.columns:
        step.children.append(Step(
            "add_column",
            {"type": coltype, "name": colname,
             "primary": "true" if colname == node.primary_key else "false"}))
    return step


def _imp_insert_row(node, lines):
    parts = []
    for field, value in node.values:
        text = expr_text(value)
        if text is None:
            return None
        parts.append(f"{field} = {text}")
    if not parts:
        return None
    return Step("add_record", {"table": node.table, "db": node.database,
                               "fields": ", ".join(parts)})


def _imp_query_db(node, lines):
    sql = expr_text(node.sql)
    if sql is None:
        return None
    params = expr_text_list(node.params)
    if params is None:
        return None
    return Step("query_db", {"var": "", "db": node.database, "sql": sql,
                             "params": params})


def _imp_update_records(node, lines):
    step = Step("update_records", {"table": node.table, "db": node.database,
                                   "all": "true" if node.all_records
                                   else "false"})
    for field, value, cond in node.sets:
        text = expr_text(value)
        if text is None:
            return None
        assign = f"{field} = {text}"
        where = expr_text(cond) if cond is not None else ""
        if not node.all_records and where == "":
            return None
        if node.all_records:
            where = ""
        step.children.append(Step("update_set",
                                  {"assign": assign, "where": where}))
    if not step.children:
        return None
    return step


def _imp_delete_records(node, lines):
    where = expr_text(node.cond) if node.cond is not None else ""
    if not node.all_records and where == "":
        return None
    if node.all_records:
        where = ""
    return Step("delete_records", {"table": node.table, "db": node.database,
                                   "where": where})


def _imp_add_column(node, lines):
    return Step("raw",
                text=(f"add a {node.coltype} column called {node.name}"
                      f" to {node.table} in {node.database}"))


def _imp_close_database(node, lines):
    return Step("close_database", {"name": node.name})


def expr_text_list(nodes):
    parts = [expr_text(n) for n in nodes]
    if any(p is None for p in parts):
        return None
    return "[" + ", ".join(parts) + "]"


_IMPORTERS = {
    "Say": _imp_say, "Assign": _imp_assign, "Ask": _imp_ask,
    "If": _imp_if, "RepeatTimes": _imp_repeat_times,
    "RepeatWhile": _imp_repeat_while, "RepeatUntil": _imp_repeat_until,
    "ForEach": _imp_for_each, "TaskDef": _imp_task_def,
    "Return": _imp_return, "CallExpr": _imp_call_expr,
    "CallStatement": _imp_call_statement, "MsgBox": _imp_msgbox,
    "CreateWindow": _imp_create_window,
    "SetWindowProperty": _imp_set_window_property,
    "ShowWindow": _imp_show_window, "CloseWindow": _imp_close_window,
    "CenterWindow": _imp_center_window, "AddControl": _imp_add_control,
    "SetControlProperty": _imp_set_control_property,
    "CreateLayout": _imp_create_layout, "RemoveTab": _imp_remove_tab,
    "CreateStatusbar": _imp_create_statusbar,
    "SetStatusField": _imp_set_status_field,
    "MenuCreate": _imp_menu_create, "MenuItemDef": _imp_menu_item,
    "MenuSeparator": _imp_menu_separator, "AddSubmenu": _imp_add_submenu,
    "CreateToolbar": _imp_create_toolbar, "AddTool": _imp_add_tool,
    "ListAddColumn": _imp_list_add_column, "ListAddRow": _imp_list_add_row,
    "ListSetColumnWidth": _imp_list_set_col_width,
    "SetWidgetFont": _imp_set_widget_font,
    "TreeAddBranch": _imp_tree_add_branch, "TreeAddLeaf": _imp_tree_add_leaf,
    "BindEvent": _imp_bind_event, "WhenClicked": _imp_when_clicked,
    "WhenChanged": _imp_when_changed, "WhenEntered": _imp_when_entered,
    "RunEventLoop": _imp_run_event_loop,
    "ListAdd": _imp_list_add, "ListSetItem": _imp_list_set_item,
    "FileWrite": _imp_file_write, "FileAppend": _imp_file_append,
    "GotoLine": _imp_goto_line, "MenuClear": _imp_menu_clear,
    "AutofitWindow": _imp_autofit, "EditorEditOp": _imp_edit_op,
    "HideControl": _imp_hide_control, "FocusControl": _imp_focus_control,
    "DestroyControl": _imp_destroy_control, "WindowState": _imp_window_state,
    "EditorSelectRange": lambda node, lines: (
        Step("select_range", {"widget": node.widget,
                              "start": expr_text(node.start),
                              "end": expr_text(node.end)})
        if expr_text(node.start) is not None
        and expr_text(node.end) is not None else None),
    "Skip": lambda node, lines: Step("skip"),
    "StopLoop": lambda node, lines: Step("stop"),
    "CancelClose": lambda node, lines: Step("cancel_close"),
    "TimerAfter": _imp_timer_after, "TimerEvery": _imp_timer_every,
    "StopTimer": _imp_stop_timer, "BusyCursor": _imp_busy_cursor,
    "CopyToClipboard": _imp_clipboard_copy,
    "ListViewSetRow": _imp_lv_set_row, "ListRemoveRow": _imp_list_remove_row,
    "ListInsertItem": _imp_list_insert_at,
    "ListSortColumn": _imp_lv_sort, "MenuRemoveItem": _imp_menu_item_remove,
    "SetScrollPos": _imp_scroll_set, "ScaleImageWidget": _imp_scale_image,
    "NavigateFocus": _imp_focus_nav, "WhenDropped": _imp_when_dropped,
    "ShowMenuPopup": _imp_popup_menu,
    "MethodCall": lambda node, lines: (
        Step("raw", text=_src_line(lines, getattr(node, "line", 1)))
        if _src_line(lines, getattr(node, "line", 1)) else None),
    "OpenDatabase": _imp_open_database, "CreateTable": _imp_create_table,
    "InsertRow": _imp_insert_row,
    "ParameterisedQuery": _imp_query_db, "UpdateRecords": _imp_update_records,
    "DeleteRecords": _imp_delete_records, "AddColumn": _imp_add_column,
    "CloseDatabase": _imp_close_database,
}




def import_source(source):
    lines = source.splitlines()
    program = sepl.Parser(sepl.Lexer(source).tokenize()).parse()
    body = program.body if isinstance(program, sepl.Program) else program
    _IMPORT_STATE["pos"] = 0
    try:
        steps = _stmts_to_steps(body, lines)
        for text in _flush_trailing(lines):
            steps.append(Step("raw", text=text))
        return steps
    finally:
        _IMPORT_STATE["pos"] = 0


# --------------------------------------------------------------------------
# The IDE window
# --------------------------------------------------------------------------
def _assign_step_lines(steps, counter, indent=0):
    mapping = {}
    for step in steps:
        comp = COMPONENTS.get(step.comp)
        mapping[id(step)] = counter[0]
        if step.comp == "raw":
            counter[0] += 1
            if step.children:
                mapping.update(_assign_step_lines(step.children, counter,
                                                  indent + 1))
        elif comp is None:
            if step.text.strip():
                counter[0] += 1
        elif step.comp == "if":
            counter[0] += 1
            split = None
            for i, child in enumerate(step.children):
                if child.comp == "otherwise":
                    split = i
                    break
            if split is None:
                mapping.update(_assign_step_lines(step.children, counter,
                                                  indent + 1))
            else:
                mapping.update(_assign_step_lines(step.children[:split],
                                                  counter, indent + 1))
                mapping[id(step.children[split])] = counter[0]
                counter[0] += 1
                mapping.update(_assign_step_lines(step.children[split + 1:],
                                                  counter, indent + 1))
        else:
            counter[0] += 1
            if comp.get("block"):
                mapping.update(_assign_step_lines(step.children, counter,
                                                  indent + 1))
    return mapping


def _collect_variables(code):
    """All variable names declared in SEPL code: assignments, constants,
    for-each loop variables, task parameters and try/error variables."""
    try:
        program = sepl.Parser(sepl.Lexer(code).tokenize()).parse()
    except Exception:
        return []
    if not isinstance(program, sepl.Node):
        program = list(program or [])
    names = []

    def add(n):
        if n and n not in names:
            names.append(n)

    def walk(nd):
        cls = type(nd).__name__
        if cls == "Assign":
            t = nd.target
            if isinstance(t, str):
                add(t)
            elif type(t).__name__ == "Identifier":
                add(t.name)
            elif type(t).__name__ == "AttributeAccess":
                base = t.obj
                if type(base).__name__ == "Identifier":
                    add(base.name)
        elif cls == "ConstantDef":
            add(nd.name)
        elif cls == "ForEach":
            add(nd.var)
        elif cls == "TaskDef":
            for pname, _default in (nd.params or []):
                add(pname)
        elif cls == "Try":
            if nd.handler_var:
                add(nd.handler_var)
        for v in getattr(nd, "__dict__", {}).values():
            if isinstance(v, sepl.Node):
                walk(v)
            elif isinstance(v, list):
                for x in v:
                    if isinstance(x, sepl.Node):
                        walk(x)

    if isinstance(program, sepl.Node):
        walk(program)
    else:
        for nd in program:
            walk(nd)
    return names


def _step_label(step):
    if step.comp == "raw":
        return step.text
    comp = COMPONENTS.get(step.comp)
    if comp is None:
        return step.text
    try:
        return comp["gen"](step.fields)
    except Exception:
        return comp["label"]


class IdeFrame(wx.Frame):
    def __init__(self, path=None):
        super().__init__(None, title="SEPL Visual IDE", size=(1000, 640),
                         style=wx.DEFAULT_FRAME_STYLE | wx.TAB_TRAVERSAL)
        try:
            self.SetSize(self.FromDIP((1000, 640)))
        except Exception:
            pass
        self.steps = []
        self.selected = None
        self.selected_parent = None
        self.path = path
        self._parents = {}
        self._flat = []
        self._syncing = False
        self._init_menu()
        self._init_ui()
        if path:
            self.open_path(path)
        if hasattr(wx, "EVT_DPI_CHANGED"):
            self.Bind(wx.EVT_DPI_CHANGED, self._on_dpi_changed)
        self.Bind(wx.EVT_CHAR_HOOK, self._on_key)
        self.Centre()
        self.Show(True)

    def _dip(self, n):
        try:
            return self.FromDIP(n)
        except Exception:
            return n

    def _on_dpi_changed(self, event):
        try:
            self.rebuild()
        except Exception:
            pass
        try:
            event.Skip()
        except Exception:
            pass

    # ---- UI construction ----

    def _init_menu(self):
        bar = wx.MenuBar()
        mfile = wx.Menu()
        self._bind_menu(mfile, "New", self.on_new)
        self._bind_menu(mfile, "Open", self.on_open)
        self._bind_menu(mfile, "Save", self.on_save)
        mfile.AppendSeparator()
        self._bind_menu(mfile, "Exit", self.on_exit)
        bar.Append(mfile, "&File")
        mprog = wx.Menu()
        self._bind_menu(mprog, "Run", self.on_run)
        self._bind_menu(mprog, "View generated SEPL", self.on_view_code)
        bar.Append(mprog, "&Program")
        mhelp = wx.Menu()
        self._bind_menu(mhelp, "About", self.on_about)
        bar.Append(mhelp, "&Help")
        self.SetMenuBar(bar)

    def _bind_menu(self, menu, label, fn):
        item = menu.Append(-1, label)
        self.Bind(wx.EVT_MENU, lambda e, f=fn: f(), item)

    def _art_bitmap(self, *names):
        for name in names:
            cid = getattr(wx, name, None)
            if cid is not None:
                try:
                    return wx.ArtProvider.GetBitmap(
                        cid, wx.ART_TOOLBAR,
                        wx.Size(self._dip(16), self._dip(16)))
                except Exception:
                    pass
        return wx.ArtProvider.GetBitmap(
            wx.ART_NORMAL_FILE, wx.ART_TOOLBAR,
            wx.Size(self._dip(16), self._dip(16)))

    def _init_ui(self):
        tb = self.CreateToolBar(wx.TB_HORIZONTAL | wx.TB_FLAT | wx.TB_TEXT)
        for label, fn, art in (
                ("Run", self.on_run, ("ART_GO_FORWARD",)),
                ("Code view", self.on_view_code, ("ART_NORMAL_FILE",)),
                ("Edit step", self.on_edit, ("ART_EDIT", "ART_PASTE")),
                ("Insert before", lambda: self.on_add(mode="before"),
                 ("ART_NEW",)),
                ("Insert after", lambda: self.on_add(mode="after"),
                 ("ART_NEW",)),
                ("Add blank line",
                 lambda: self.on_add(comp_id="raw", mode="after"),
                 ("ART_PLUS", "ART_NEW")),
                ("Toggle tree", self.on_toggle_tree,
                 ("ART_FOLDER_OPEN", "ART_FOLDER")),
                ("Show variables", self.on_show_variables,
                 ("ART_LIST_VIEW", "ART_FIND")),
                ("Up", lambda: self.on_move(-1), ("ART_GO_UP",)),
                ("Down", lambda: self.on_move(1), ("ART_GO_DOWN",)),
                ("Indent", self.on_indent,
                 ("ART_INDENT", "ART_GO_FORWARD")),
                ("Outdent", self.on_outdent,
                 ("ART_OUTDENT", "ART_GO_BACK")),
                ("Delete", self.on_delete, ("ART_DELETE",))):
            tool = tb.AddTool(-1, label, self._art_bitmap(*art), label)
            tb.Bind(wx.EVT_TOOL, lambda e, f=fn: f(), tool)
        tb.Realize()

        root = wx.Panel(self)
        root.SetSizer(wx.BoxSizer(wx.VERTICAL))
        vs = root.GetSizer()

        split = wx.BoxSizer(wx.HORIZONTAL)
        vs.Add(split, 1, wx.EXPAND)

        leftcol = wx.Panel(root)
        leftcol.SetSizer(wx.BoxSizer(wx.VERTICAL))
        leftcol.GetSizer().Add(wx.StaticText(leftcol, label="Components:"),
                               0, wx.ALL, self._dip(2))
        self.browser = wx.TreeCtrl(leftcol, size=(self._dip(180), -1))
        leftcol.GetSizer().Add(self.browser, 1, wx.EXPAND)
        self.browser.Bind(wx.EVT_TREE_ITEM_ACTIVATED, self.on_browser_activate)
        self._fill_browser()
        root_item = self.browser.GetRootItem()
        if root_item.IsOk():
            self.browser.Expand(root_item)
        leftcol.SetMinSize(self._dip((180, -1)))
        split.Add(leftcol, 0, wx.EXPAND | wx.ALL, self._dip(4))

        rightcol = wx.Panel(root)
        rightcol.SetSizer(wx.BoxSizer(wx.VERTICAL))
        rightcol.GetSizer().Add(wx.StaticText(rightcol,
                                              label="Steps (indentation):"),
                                0, wx.ALL, self._dip(2))
        self.steps_tree = wx.TreeCtrl(rightcol,
                                      style=wx.TR_HAS_BUTTONS)
        rightcol.GetSizer().Add(self.steps_tree, 1, wx.EXPAND | wx.ALL,
                                self._dip(2))
        self.steps_tree.Bind(wx.EVT_TREE_SEL_CHANGED,
                             self.on_steps_tree_select)
        self.steps_tree.Bind(wx.EVT_TREE_ITEM_ACTIVATED,
                             self.on_steps_tree_activate)
        split.Add(rightcol, 1, wx.EXPAND | wx.ALL, self._dip(4))

        navcol = wx.Panel(root)
        navcol.SetSizer(wx.BoxSizer(wx.VERTICAL))
        navcol.GetSizer().Add(wx.StaticText(navcol, label="Functions:"),
                              0, wx.ALL, self._dip(2))
        self.func_tree = wx.TreeCtrl(navcol, size=(self._dip(200), -1),
                                     style=wx.TR_HIDE_ROOT
                                     | wx.TR_HAS_BUTTONS)
        navcol.GetSizer().Add(self.func_tree, 1, wx.EXPAND)
        self.func_tree.Bind(wx.EVT_TREE_SEL_CHANGED,
                            self.on_func_tree_select)
        navcol.GetSizer().Add(wx.StaticText(navcol, label="GUI elements:"),
                              0, wx.ALL, self._dip(2))
        self.gui_tree = wx.TreeCtrl(navcol, size=(self._dip(200), -1),
                                    style=wx.TR_HIDE_ROOT | wx.TR_HAS_BUTTONS
                                    | wx.TR_LINES_AT_ROOT)
        navcol.GetSizer().Add(self.gui_tree, 2, wx.EXPAND)
        self.gui_tree.Bind(wx.EVT_TREE_SEL_CHANGED,
                           self.on_gui_tree_select)
        navcol.SetMinSize(self._dip((190, -1)))
        split.Add(navcol, 0, wx.EXPAND | wx.ALL, self._dip(4))

        self.status = wx.StaticText(root, label="Ready")
        vs.Add(self.status, 0, wx.EXPAND | wx.ALL, self._dip(4))

    def _fill_browser(self):
        self.browser.AddRoot("Components")
        cats = []
        for cid in _ORDER:
            comp = COMPONENTS[cid]
            if comp["cat"] not in cats:
                cats.append(comp["cat"])
        self._cat_nodes = {}
        for cat in cats:
            node = self.browser.AppendItem(self.browser.GetRootItem(), cat)
            self._cat_nodes[cat] = node
        for cid in _ORDER:
            comp = COMPONENTS[cid]
            item = self.browser.AppendItem(self._cat_nodes[comp["cat"]],
                                           comp["label"])
            self._comp_by_item = getattr(self, "_comp_by_item", {})
            self._comp_by_item[item] = cid

    # ---- steps rendering ----

    def rebuild(self):
        self._parents = {}
        self._flat = []
        self._walk_steps(self.steps, 0, None)
        self._rebuild_steps_tree()
        self._rebuild_func_tree()
        self._rebuild_gui_tree()
        self._update_status()

    # ---- function and GUI-element navigation ----

    def _rebuild_func_tree(self):
        tree = getattr(self, "func_tree", None)
        if tree is None:
            return
        self._syncing = True
        try:
            try:
                tree.DeleteAllItems()
            except Exception:
                pass
            self._func_items = {}
            self._func_item_steps = {}
            root = tree.AddRoot("Functions")
            for st in self._flat:
                if st.comp == "task_def":
                    label = st.fields.get("name", "?")
                    item = tree.AppendItem(root, label)
                    self._func_items[id(st)] = item
                    self._func_item_steps[item] = st
        finally:
            self._syncing = False

    _GUI_CREATE = (
        set(_ADD_PHRASES.values()) | {
            "new_window", "vlayout", "hlayout", "gridlayout", "tablayout",
            "add_tab", "add_heading", "add_separator", "statusbar",
            "toolbar", "menu", "menu_sub", "menu_item", "tool",
            "tree_branch", "tree_leaf",
        }
    )

    _GUI_PARENTS = {
        "new_window": lambda f: None,
        "vlayout": lambda f: f.get("parent") or "",
        "hlayout": lambda f: f.get("parent") or "",
        "gridlayout": lambda f: f.get("parent") or "",
        "tablayout": lambda f: f.get("parent") or "",
        "add_tab": lambda f: f.get("tabs") or "",
        "statusbar": lambda f: f.get("win") or "",
        "toolbar": lambda f: f.get("win") or "",
        "menu": lambda f: f.get("win") or "",
        "menu_sub": lambda f: f.get("menu") or "",
        "menu_item": lambda f: f.get("menu") or "",
        "tool": lambda f: f.get("toolbar") or "",
        "tree_branch": lambda f: f.get("tree") or "",
        "tree_leaf": lambda f: f.get("branch") or "",
    }

    @staticmethod
    def _gui_display_name(st):
        name = st.fields.get("name", "")
        if not name and st.comp == "menu_item":
            text = st.fields.get("text", "")
            name = text.strip('"') or "menu_item"
        return name or st.comp

    def on_show_variables(self):
        code = steps_to_code(self.steps)
        variables = _collect_variables(code)

        frame = wx.Frame(None, title="Variables",
                         size=self._dip((340, 520)))
        self._vars_frame = frame
        panel = wx.Panel(frame)
        panel.SetSizer(wx.BoxSizer(wx.VERTICAL))
        tree = wx.TreeCtrl(panel, style=wx.TR_HAS_BUTTONS
                           | wx.TR_LINES_AT_ROOT | wx.TR_HIDE_ROOT)
        panel.GetSizer().Add(tree, 1, wx.EXPAND | wx.ALL, self._dip(6))
        root = tree.AddRoot("Names")
        vbranch = tree.AppendItem(root, f"Variables ({len(variables)})")
        for n in variables:
            tree.AppendItem(vbranch, n)
        tree.Expand(vbranch)
        close = wx.Button(panel, label="Close")
        close.Bind(wx.EVT_BUTTON, lambda e: frame.Close())
        panel.GetSizer().Add(close, 0, wx.ALIGN_CENTER | wx.ALL, self._dip(6))
        frame.Bind(wx.EVT_CLOSE, lambda e: frame.Destroy())
        frame.Show()

    def _rebuild_gui_tree(self):
        tree = getattr(self, "gui_tree", None)
        if tree is None:
            return
        self._syncing = True
        try:
            try:
                tree.DeleteAllItems()
            except Exception:
                pass
            self._gui_items = {}
            self._gui_item_steps = {}
            entries = []

            def collect(stmts, cur):
                for st in stmts:
                    if st.comp == "new_window":
                        name = st.fields.get("name", "")
                        entries.append([name, "", st, False])
                        cur = name
                    elif st.comp in self._GUI_PARENTS:
                        parent = self._GUI_PARENTS[st.comp](st.fields) or cur
                        name = st.fields.get("name", "") or st.comp
                        entries.append([name, parent, st, False])
                    elif st.comp in self._GUI_CREATE:
                        name = st.fields.get("name", "") or st.comp
                        entries.append([name,
                                        st.fields.get("target", "") or cur,
                                        st, False])
                    if st.children:
                        collect(st.children, cur)

            collect(self.steps, "")
            root = tree.AddRoot("GUI elements")

            def attach_all(parent_name, parent_item):
                for entry in entries:
                    if entry[3] or entry[1] != parent_name:
                        continue
                    entry[3] = True
                    st = entry[2]
                    name = self._gui_display_name(st)
                    label = f"{name} ({st.comp})"
                    item = tree.AppendItem(parent_item, label)
                    self._gui_items[id(st)] = item
                    self._gui_item_steps[item] = st
                    attach_all(entry[0], item)

            attach_all("", root)
            for entry in entries:
                if not entry[3]:
                    entry[3] = True
                    st = entry[2]
                    name = self._gui_display_name(st)
                    label = f"{name} ({st.comp})"
                    item = tree.AppendItem(root, label)
                    self._gui_items[id(st)] = item
                    self._gui_item_steps[item] = st
        finally:
            self._syncing = False

    def on_func_tree_select(self, event):
        if self._syncing:
            try:
                event.Skip()
            except Exception:
                pass
            return
        try:
            item = event.GetItem()
        except Exception:
            return
        step = getattr(self, "_func_item_steps", {}).get(item)
        if step is not None and step is not self.selected:
            self.select(step)

    def on_gui_tree_select(self, event):
        if self._syncing:
            try:
                event.Skip()
            except Exception:
                pass
            return
        try:
            item = event.GetItem()
        except Exception:
            return
        step = getattr(self, "_gui_item_steps", {}).get(item)
        if step is not None and step is not self.selected:
            self.select(step)

    def _rebuild_steps_tree(self):
        tree = getattr(self, "steps_tree", None)
        if tree is None:
            return
        self._syncing = True
        try:
            try:
                tree.Freeze()
            except Exception:
                pass
            try:
                tree.DeleteAllItems()
            except Exception:
                pass
            self._tree_items = {}
            self._tree_item_steps = {}
            self._tree_item_parents = {}
            root = tree.AddRoot("Program")
            self._tree_root = root

            counter = [1]
            self._step_line_map = _assign_step_lines(self.steps, counter)

            def add_all(steps, parent_item):
                cur = parent_item
                for st in steps:
                    label = _step_label(st)
                    if st.comp == "otherwise":
                        gp = self._tree_item_parents.get(parent_item)
                        item = tree.AppendItem(gp if gp is not None
                                               else parent_item, label)
                        cur = item
                    else:
                        item = tree.AppendItem(cur, label)
                    self._tree_items[id(st)] = item
                    self._tree_item_steps[item] = st
                    self._tree_item_parents[item] = (self._tree_item_parents
                                                     .get(parent_item,
                                                          parent_item)
                                                     if st.comp == "otherwise"
                                                     else cur)
                    if st.children:
                        add_all(st.children, item)

            add_all(self.steps, root)
            try:
                tree.Expand(root)
            except Exception:
                pass
            if self.selected is not None \
                    and id(self.selected) in self._tree_items:
                item = self._tree_items[id(self.selected)]
                p = self._tree_item_parents.get(item)
                while p is not None:
                    try:
                        tree.Expand(p)
                    except Exception:
                        break
                    p = self._tree_item_parents.get(p)
                try:
                    tree.SelectItem(item)
                    tree.EnsureVisible(item)
                except Exception:
                    pass
            try:
                tree.Thaw()
            except Exception:
                pass
        finally:
            self._syncing = False

    def on_steps_tree_activate(self, event):
        try:
            item = event.GetItem()
        except Exception:
            item = None
        step = getattr(self, "_tree_item_steps", {}).get(item)
        if step is not None:
            self.selected = step
            self.on_edit()

    def on_steps_tree_select(self, event):
        if self._syncing:
            try:
                event.Skip()
            except Exception:
                pass
            return
        try:
            item = event.GetItem()
        except Exception:
            return
        step = getattr(self, "_tree_item_steps", {}).get(item)
        if step is not None and step is not self.selected:
            self.select(step)

    def _walk_steps(self, steps, depth, parent, block_depth=None):
        for step in steps:
            self._parents[id(step)] = (parent, steps)
            self._flat.append(step)
            comp = COMPONENTS.get(step.comp, {})
            if comp.get("block") or step.children:
                self._walk_steps(step.children, depth + 1, step,
                                 block_depth=depth if comp.get("block")
                                 else None)

    def select(self, step):
        self.selected = step
        tree = getattr(self, "steps_tree", None)
        if tree is not None:
            item = getattr(self, "_tree_items", {}).get(id(step))
            if item is not None:
                try:
                    p = getattr(self, "_tree_item_parents", {}).get(item)
                    while p is not None:
                        tree.Expand(p)
                        p = getattr(self, "_tree_item_parents", {}).get(p)
                except Exception:
                    pass
                try:
                    tree.SelectItem(item)
                    tree.EnsureVisible(item)
                except Exception:
                    pass
        self._update_status()

    def _update_status(self):
        try:
            n = self._count(self.steps)
            name = os.path.basename(self.path) if self.path else "(untitled)"
            line = getattr(self, "_step_line_map", {}).get(
                id(self.selected))
            self.status.SetLabel(
                f"{name} - {n} steps"
                + (f" - selected: {_step_label(self.selected)[:60]}"
                   if self.selected is not None else "")
                + (f" - line {line}" if line is not None else ""))
        except Exception:
            pass

    def _count(self, steps):
        n = 0
        for s in steps:
            n += 1
            n += self._count(s.children)
        return n

    # ---- editing operations ----

    def on_add(self, comp_id=None, inside=False, mode=""):
        if comp_id is None:
            comp_id = getattr(self, "_pending_comp", None)
        if comp_id is None:
            return
        if inside and not mode:
            mode = "inside"
        if not mode:
            mode = "after"
        step = Step(comp_id, {f[0]: f[2] for f in
                              COMPONENTS[comp_id]["fields"]})
        target_list, index = self._insert_point(mode)
        target_list.insert(index, step)
        self.selected = step
        self.rebuild()

    def _insert_point(self, mode="after"):
        sel = self.selected
        if sel is None:
            return self.steps, len(self.steps)
        _parent, siblings = self._parents.get(id(sel), (None, self.steps))
        comp = COMPONENTS.get(sel.comp, {})
        if mode == "inside" and comp.get("block"):
            return sel.children, 0
        if sel.comp == "otherwise":
            return siblings, siblings.index(sel) + 1
        if mode == "before":
            return siblings, siblings.index(sel)
        return siblings, siblings.index(sel) + 1

    # ---- keyboard navigation ----

    def _nav(self, delta):
        flat = self._flat
        if not flat:
            return
        idx = None
        for i, s in enumerate(flat):
            if s is self.selected:
                idx = i
                break
        if idx is None:
            self.select(flat[0])
            return
        self.select(flat[(idx + delta) % len(flat)])

    def _nav_out(self):
        if self.selected is None:
            return
        parent = self._parents.get(id(self.selected), (None, None))[0]
        if parent is not None:
            self.select(parent)

    def _nav_in(self):
        sel = self.selected
        if sel is None:
            return
        comp = COMPONENTS.get(sel.comp, {})
        if comp.get("block") and sel.children:
            self.select(sel.children[0])

    def _on_key(self, event):
        try:
            key = event.GetKeyCode()
        except Exception:
            try:
                event.Skip()
            except Exception:
                pass
            return
        if key not in (wx.WXK_UP, wx.WXK_DOWN, wx.WXK_LEFT, wx.WXK_RIGHT,
                       wx.WXK_RETURN):
            try:
                event.Skip()
            except Exception:
                pass
            return
        focus = None
        try:
            focus = wx.Window.FindFocus()
        except Exception:
            pass
        if focus is not None and type(focus).__name__ in (
                "TextCtrl", "TreeCtrl", "ComboBox", "Slider", "SpinCtrl",
                "StyledTextCtrl", "Button", "CheckBox", "Choice"):
            try:
                event.Skip()
            except Exception:
                pass
            return
        if key == wx.WXK_UP:
            self._nav(-1)
        elif key == wx.WXK_DOWN:
            self._nav(1)
        elif key == wx.WXK_LEFT:
            self._nav_out()
        elif key == wx.WXK_RIGHT:
            self._nav_in()
        elif key == wx.WXK_RETURN:
            self.on_edit()

    def on_edit(self):
        step = self.selected
        if step is None:
            return
        if step.comp == "raw":
            new_text = self._prompt_line("SEPL line", step.text)
            if new_text is not None:
                step.text = new_text
                self.rebuild()
            return
        comp = COMPONENTS.get(step.comp)
        if comp is None:
            return
        values = None
        if hasattr(wx, "Dialog"):
            try:
                values = self._edit_form(comp, step)
            except Exception:
                values = None
        if values is self._EDIT_CANCELLED:
            return
        if values is None:
            values = {}
            for f in comp["fields"]:
                value = self._prompt_line(f[1], step.fields.get(f[0], f[2]))
                if value is None:
                    return
                values[f[0]] = value
        step.fields.update(values)
        self.rebuild()

    _EDIT_CANCELLED = object()

    def _edit_form(self, comp, step):
        dlg = wx.Dialog(None, title=comp["label"], size=(560, -1))
        try:
            dlg.SetSize(dlg.FromDIP((560, -1)))
        except Exception:
            pass
        outer = wx.BoxSizer(wx.VERTICAL)
        grid = wx.FlexGridSizer(0, 2, 6, 8)
        try:
            grid.AddGrowableCol(1)
        except Exception:
            pass
        ctrls = {}
        for f in comp["fields"]:
            key, prompt, default = f[0], f[1], f[2]
            kind = f[3] if len(f) > 3 else "str"
            label = prompt + ("  (expression)" if kind == "expr" else "")
            grid.Add(wx.StaticText(dlg, label=label), 0,
                     wx.ALIGN_CENTER_VERTICAL)
            tc = wx.TextCtrl(dlg, value=str(step.fields.get(key, default)))
            grid.Add(tc, 1, wx.EXPAND)
            ctrls[key] = tc
        outer.Add(grid, 0, wx.EXPAND | wx.LEFT | wx.RIGHT | wx.TOP,
                  self._dip(12))
        btns = wx.BoxSizer(wx.HORIZONTAL)
        ok_btn = wx.Button(dlg, wx.ID_OK, label="OK")
        try:
            ok_btn.SetDefault()
        except Exception:
            pass
        cancel_btn = wx.Button(dlg, wx.ID_CANCEL, label="Cancel")
        btns.Add(ok_btn, 0, wx.RIGHT, self._dip(6))
        btns.Add(cancel_btn, 0)
        outer.Add(btns, 0, wx.ALIGN_RIGHT | wx.ALL, self._dip(10))
        dlg.SetSizer(outer)
        dlg.CentreOnScreen()
        result = dlg.ShowModal()
        values = {k: tc.GetValue() for k, tc in ctrls.items()}
        try:
            dlg.Destroy()
        except Exception:
            pass
        if result != wx.ID_OK:
            return self._EDIT_CANCELLED
        return values

    def _prompt_line(self, prompt, value):
        dlg = wx.TextEntryDialog(None, prompt, "SEPL Visual IDE", str(value))
        try:
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetValue()
        finally:
            try:
                dlg.Destroy()
            except Exception:
                pass
        return None

    def on_toggle_tree(self):
        self._trees_expanded = not getattr(self, "_trees_expanded", False)
        for tree in (self.steps_tree, self.gui_tree):
            try:
                if self._trees_expanded:
                    tree.ExpandAll()
                else:
                    tree.CollapseAll()
            except Exception:
                pass
        try:
            self.steps_tree.Expand(self._tree_root)
        except Exception:
            pass
        self.status.SetLabel("Tree expanded" if self._trees_expanded
                             else "Tree collapsed")

    def on_delete(self):
        step = self.selected
        if step is None:
            return
        parent, siblings = self._parents.get(id(step), (None, self.steps))
        i = siblings.index(step) if step in siblings else 0
        if step in siblings:
            siblings.remove(step)
        if siblings:
            self.selected = siblings[min(i, len(siblings) - 1)]
        elif parent is not None:
            self.selected = parent
        else:
            self.selected = None
        self.rebuild()

    def on_move(self, delta):
        step = self.selected
        if step is None:
            return
        _parent, siblings = self._parents.get(id(step), (None, self.steps))
        i = siblings.index(step)
        j = i + delta
        if 0 <= j < len(siblings):
            siblings[i], siblings[j] = siblings[j], siblings[i]
            self.rebuild()

    def on_indent(self):
        step = self.selected
        if step is None:
            return
        _parent, siblings = self._parents.get(id(step), (None, self.steps))
        i = siblings.index(step)
        if i == 0:
            self.status.SetLabel(
                "Nothing above this step to indent it under")
            return
        prev = siblings[i - 1]
        if not COMPONENTS.get(prev.comp, {}).get("block"):
            self.status.SetLabel(
                "The step above is not a block (if, loop, when, task...)")
            return
        siblings.remove(step)
        prev.children.append(step)
        self.selected = step
        self.rebuild()

    def on_outdent(self):
        step = self.selected
        if step is None:
            return
        parent, siblings = self._parents.get(id(step), (None, self.steps))
        if parent is None:
            self.status.SetLabel("This step is already at top level")
            return
        siblings.remove(step)
        p_parent, p_siblings = self._parents.get(id(parent),
                                                 (None, self.steps))
        p_siblings.insert(p_siblings.index(parent) + 1, step)
        self.selected = step
        self.rebuild()

    # ---- browser events ----

    def on_browser_activate(self, event):
        try:
            comp_id = self._comp_by_item.get(event.GetItem())
        except Exception:
            comp_id = None
        if comp_id:
            self.on_add(comp_id=comp_id, mode="after")

    # ---- file operations ----

    def on_new(self):
        self.steps = []
        self.selected = None
        self.path = None
        self.rebuild()

    def on_open(self):
        dlg = wx.FileDialog(None, "Open SEPL program", style=wx.FD_OPEN)
        try:
            if dlg.ShowModal() == wx.ID_OK:
                self.open_path(dlg.GetPath())
        finally:
            try:
                dlg.Destroy()
            except Exception:
                pass

    def open_path(self, path):
        try:
            with open(path, "r", encoding="utf-8") as f:
                source = f.read()
            self.steps = import_source(source)
            self.path = path
            self.selected = None
            self.rebuild()
            self.status.SetLabel(f"Opened {path} - {self._count(self.steps)} steps")
        except Exception as exc:
            self._error(f"Cannot open {path}:\n{exc}")

    def on_save(self):
        if self.path is None:
            dlg = wx.FileDialog(None, "Save SEPL program",
                                style=wx.FD_SAVE | wx.FD_OVERWRITE_PROMPT)
            try:
                if dlg.ShowModal() != wx.ID_OK:
                    return
                self.path = dlg.GetPath()
            finally:
                try:
                    dlg.Destroy()
                except Exception:
                    pass
        try:
            with open(self.path, "w", encoding="utf-8") as f:
                f.write(steps_to_code(self.steps))
            self.status.SetLabel(f"Saved {self.path}")
        except Exception as exc:
            self._error(f"Cannot save {self.path}:\n{exc}")

    def on_run(self):
        code = steps_to_code(self.steps)
        try:
            fd, tmp = tempfile.mkstemp(suffix=".se", prefix="sepl_ide_")
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                f.write(code)
        except Exception as exc:
            self._error(f"Cannot create a temporary file:\n{exc}")
            return
        sepl_py = os.path.join(_HERE, "sepl.py")
        if not os.path.exists(sepl_py):
            self._error(f"sepl.py not found next to sepl_ide.py:\n{sepl_py}")
            return
        try:
            subprocess.Popen([sys.executable, sepl_py, tmp],
                             cwd=os.path.dirname(self.path or tmp) or None)
            self.status.SetLabel("Program started (run output goes to the "
                                 "console that started the IDE)")
        except Exception as exc:
            self._error(f"Cannot start the program:\n{exc}")

    def on_view_code(self):
        code = steps_to_code(self.steps)
        frame = wx.Frame(None, title="Generated SEPL", size=(640, 480))
        try:
            frame.SetSize(frame.FromDIP((640, 480)))
        except Exception:
            pass
        frame.SetSizer(wx.BoxSizer(wx.VERTICAL))
        txt = wx.TextCtrl(frame, value=code,
                          style=wx.TE_MULTILINE | wx.TE_READONLY)
        mono = txt.GetFont()
        try:
            mono.SetFaceName("Consolas")
            txt.SetFont(mono)
        except Exception:
            pass
        frame.GetSizer().Add(txt, 1, wx.EXPAND)
        frame.CentreOnScreen()
        frame.Show(True)

    def on_about(self):
        wx.MessageBox(
            "SEPL Visual IDE - build programs from steps, PWCT-style.\n"
            "Pick a component on the left, edit the fields, and SEPL code\n"
            "is generated for you.",
            "About", wx.OK | wx.ICON_INFORMATION)

    def on_exit(self):
        self.Close(True)

    def _error(self, text):
        self.status.SetLabel("Error - see the dialog")
        wx.MessageBox(text, "SEPL Visual IDE", wx.OK | wx.ICON_ERROR)


def _enable_windows_dpi_awareness():
    if sys.platform != "win32":
        return
    try:
        import ctypes
        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(2)
        except Exception:
            ctypes.windll.user32.SetProcessDPIAware()
    except Exception:
        pass


def run(args=None):
    args = list(args or [])
    _enable_windows_dpi_awareness()
    app = wx.App(False)
    frame = IdeFrame(args[0] if args else None)
    app.MainLoop()
    return 0


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
