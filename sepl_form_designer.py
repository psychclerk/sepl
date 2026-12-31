"""
sepl_form_designer.py — a Freeform-style visual form designer for SEPL.

Draw your window on a canvas: pick controls from the palette, drag them
where you want, resize, double-click to edit properties. When you are
done, the designer converts the layout into SEPL source code — window,
layouts row by row, controls, and event handler outlines — ready to paste
into a .se file. Forms are saved as .seform files.

Run it with:
    python sepl.py --designer
    python sepl.py --designer myform.seform
"""

import os
import sys

import wx

SNAP = 5                 # drag/nudge snaps to this grid (Freeform-style)
ROW_TOLERANCE = 24       # controls within this vertical distance share a row
MIN_SIZE = 20

# type -> (palette label, default w, default h, default text)
PALETTE = [
    ("label",     "Label",        90, 22, "Label"),
    ("heading",   "Heading",      160, 28, "Heading"),
    ("textbox",   "Text box",     140, 26, ""),
    ("textarea",  "Text area",    200, 80, ""),
    ("button",    "Button",       90, 30, "Click me"),
    ("checkbox",  "Checkbox",     130, 24, "Option"),
    ("radio",     "Radio button", 130, 24, "Option"),
    ("dropdown",  "Dropdown",     130, 26, ""),
    ("list",      "List",         150, 110, ""),
    ("slider",    "Slider",       150, 28, ""),
    ("spinner",   "Spinner",      90, 26, ""),
    ("progress",  "Progress bar", 160, 22, ""),
    ("datepicker", "Date picker", 120, 26, ""),
    ("separator", "Separator",    200, 8, ""),
]

# controls that get an event handler outline in generated code
EVENTS = {
    "button": "clicked",
    "checkbox": "changed",
    "radio": "changed",
    "dropdown": "changed",
    "list": "changed",
    "slider": "changed",
    "spinner": "changed",
    "datepicker": "changed",
}


def palette_label(ctype):
    for t, label, _w, _h, _x in PALETTE:
        if t == ctype:
            return label
    return ctype


def default_size(ctype):
    for t, _l, w, h, _x in PALETTE:
        if t == ctype:
            return w, h
    return 100, 26


# --------------------------------------------------------------------------
# document model (pure, no wx — unit-testable)
# --------------------------------------------------------------------------

class FormDoc:
    def __init__(self):
        self.title = "My window"
        self.width = 640
        self.height = 480
        self.center = True
        self.controls = []  # list of dicts

    def auto_name(self, ctype):
        n = 1
        names = {c["name"] for c in self.controls}
        while "%s%d" % (ctype, n) in names:
            n += 1
        return "%s%d" % (ctype, n)

    def add_control(self, ctype, x=None, y=None):
        w, h = default_size(ctype)
        if x is None:
            x = 20 + (len(self.controls) % 6) * 20
            y = 20 + (len(self.controls) % 6) * 18
        ctrl = {"type": ctype, "name": self.auto_name(ctype),
                "text": dict((t, tx) for t, _l, _w, _h, tx in PALETTE)
                .get(ctype, ""),
                "x": x, "y": y, "w": w, "h": h, "items": []}
        self.controls.append(ctrl)
        return ctrl

    def hit_test(self, mx, my):
        """Topmost control containing the point, or None."""
        for ctrl in reversed(self.controls):
            if (ctrl["x"] <= mx <= ctrl["x"] + ctrl["w"]
                    and ctrl["y"] <= my <= ctrl["y"] + ctrl["h"]):
                return ctrl
        return None


def _quote(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def form_to_text(form):
    lines = ["SEPLFORM 1",
             "window title=%s size=%dx%d center=%s" % (
                 _quote(form.title), form.width, form.height,
                 "yes" if form.center else "no")]
    for c in form.controls:
        parts = ["control", "type=" + c["type"], "name=" + c["name"],
                 "text=%s" % _quote(c.get("text", "")),
                 "x=%d" % c["x"], "y=%d" % c["y"],
                 "w=%d" % c["w"], "h=%d" % c["h"]]
        if c.get("items"):
            parts.append("items=%s" % _quote("|".join(c["items"])))
        lines.append(" ".join(parts))
    return "\n".join(lines) + "\n"


def form_from_text(text):
    form = FormDoc()
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("window "):
            fields = _parse_fields(line[len("window "):])
            form.title = _unquote(fields.get("title", form.title))
            size = fields.get("size", "")
            if "x" in size:
                w, h = size.split("x", 1)
                form.width, form.height = int(w), int(h)
            form.center = fields.get("center", "yes") == "yes"
        elif line.startswith("control "):
            f = _parse_fields(line[len("control "):])
            ctrl = {
                "type": f.get("type", "label"),
                "name": f.get("name", "control1"),
                "text": _unquote(f.get("text", "")),
                "x": int(f.get("x", 20)), "y": int(f.get("y", 20)),
                "w": int(f.get("w", 100)), "h": int(f.get("h", 26)),
                "items": [i for i in _unquote(
                    f.get("items", "")).split("|") if i],
            }
            form.controls.append(ctrl)
    return form


def _parse_fields(rest):
    fields = {}
    token = ""
    in_quote = False
    parts = []
    for ch in rest:
        if ch == '"':
            in_quote = not in_quote
            token += ch
        elif ch == " " and not in_quote:
            if token:
                parts.append(token)
                token = ""
        else:
            token += ch
    if token:
        parts.append(token)
    for part in parts:
        if "=" in part:
            key, _, value = part.partition("=")
            fields[key.strip()] = value
    return fields


def _unquote(s):
    s = str(s)
    if len(s) >= 2 and s[0] == '"' and s[-1] == '"':
        s = s[1:-1]
    return s.replace('\\"', '"').replace("\\\\", "\\")


# --------------------------------------------------------------------------
# code generation (pure, unit-testable): the Freeform "produce code" step
# --------------------------------------------------------------------------

def bucket_rows(controls, tol=ROW_TOLERANCE):
    """Group controls into visual rows by y, left-to-right inside a row."""
    rows = []
    for ctrl in sorted(controls, key=lambda c: (c["y"], c["x"])):
        for row in rows:
            if abs(ctrl["y"] - row[0]["y"]) <= tol:
                row.append(ctrl)
                break
        else:
            rows.append([ctrl])
    for row in rows:
        row.sort(key=lambda c: c["x"])
    return rows


def control_lines(ctrl, parent):
    t = ctrl["type"]
    name = ctrl["name"]
    text = ctrl.get("text", "")
    lines = []
    if t == "label":
        lines.append("add a label called %s to %s" % (name, parent))
        if text:
            lines.append("set %s caption to %s" % (name, _quote(text)))
    elif t == "heading":
        lines.append("add a heading saying %s to %s"
                     % (_quote(text or "Heading"), parent))
    elif t == "textbox":
        lines.append("add a text box called %s to %s" % (name, parent))
        if text:
            lines.append("set %s text to %s" % (name, _quote(text)))
    elif t == "textarea":
        lines.append("add a text area called %s to %s" % (name, parent))
        if text:
            lines.append("set %s text to %s" % (name, _quote(text)))
    elif t == "button":
        lines.append("add a button called %s to %s" % (name, parent))
        if text:
            lines.append("set %s caption to %s" % (name, _quote(text)))
    elif t == "checkbox":
        lines.append("add a checkbox called %s saying %s to %s"
                     % (name, _quote(text), parent))
    elif t == "radio":
        lines.append("add a radio button called %s saying %s to %s"
                     % (name, _quote(text), parent))
    elif t == "dropdown":
        lines.append("add a dropdown called %s to %s" % (name, parent))
    elif t == "list":
        lines.append("add a list called %s to %s" % (name, parent))
    elif t == "slider":
        lines.append("add a slider called %s to %s" % (name, parent))
    elif t == "spinner":
        lines.append("add a spinner called %s to %s" % (name, parent))
    elif t == "progress":
        lines.append("add a progress bar called %s to %s" % (name, parent))
    elif t == "datepicker":
        lines.append("add a date picker called %s to %s" % (name, parent))
    elif t == "separator":
        lines.append("add a separator to %s" % parent)
    else:
        lines.append("# unknown control type: " + t)
    if t in ("dropdown", "list") and ctrl.get("items"):
        lines.append("set %s items to [%s]" % (
            name, ", ".join(_quote(i) for i in ctrl["items"])))
    return lines


def generate_sepl(form):
    out = []
    out.append("# %s - designed with the SEPL form designer" % form.title)
    out.append("# Run with: python sepl.py this-file.se")
    out.append("")
    out.append("create a window called mainWindow")
    out.append("set its title to %s" % _quote(form.title))
    out.append("set its size to %d by %d" % (form.width, form.height))
    if form.center:
        out.append("center the window mainWindow")
    out.append("")
    out.append("create a vertical layout called mainCol on mainWindow")
    for i, row in enumerate(bucket_rows(form.controls), start=1):
        row_name = "row%d" % i
        out.append("")
        out.append("create a horizontal layout called %s on mainCol"
                   % row_name)
        for ctrl in row:
            out.extend(control_lines(ctrl, row_name))
    handlers = [c for c in form.controls if c["type"] in EVENTS]
    if handlers:
        out.append("")
        out.append("# event handlers - put your program logic here")
        for ctrl in handlers:
            event = EVENTS[ctrl["type"]]
            out.append("")
            out.append("when %s is %s:" % (ctrl["name"], event))
            out.append("    # your code goes here")
            out.append('    say "%s %s"' % (ctrl["name"], event))
    out.append("")
    out.append("show the mainWindow")
    out.append("run the event loop")
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------
# wx UI
# --------------------------------------------------------------------------

def _font(dc, size=9, bold=False):
    weight = wx.FONTWEIGHT_BOLD if bold else wx.FONTWEIGHT_NORMAL
    dc.SetFont(wx.Font(size, wx.FONTFAMILY_SWISS, wx.FONTSTYLE_NORMAL,
                       weight))


class Canvas(wx.Panel):
    def __init__(self, parent, frame):
        super().__init__(parent, size=(-1, -1),
                         style=wx.FULL_REPAINT_ON_RESIZE)
        self.frame = frame
        self.SetBackgroundColour(wx.Colour(235, 233, 226))
        self.SetFocus()
        self.Bind(wx.EVT_PAINT, self.on_paint)
        self.Bind(wx.EVT_LEFT_DOWN, self.on_left_down)
        self.Bind(wx.EVT_LEFT_UP, self.on_left_up)
        self.Bind(wx.EVT_MOTION, self.on_motion)
        self.Bind(wx.EVT_LEFT_DCLICK, self.on_dclick)
        self.Bind(wx.EVT_KEY_DOWN, self.on_key)
        self.drag_mode = None  # None, "move", "resize"
        self.drag_start = None
        self.drag_orig = None

    # ---- geometry helpers -------------------------------------------------
    def window_rect(self):
        f = self.frame.form
        return wx.Rect(24, 24, f.width + 12, f.height + 30)

    def handle_rect(self, ctrl):
        return wx.Rect(ctrl["x"] + ctrl["w"] - 4, ctrl["y"] + ctrl["h"] - 4,
                       9, 9)

    # ---- painting ---------------------------------------------------------
    def on_paint(self, event):
        f = self.frame.form
        dc = wx.PaintDC(self)
        dc.SetBackground(wx.Brush(self.GetBackgroundColour()))
        dc.Clear()
        # the form window mock
        win = self.window_rect()
        dc.SetBrush(wx.Brush(wx.Colour(240, 240, 240)))
        dc.SetPen(wx.Pen(wx.Colour(80, 80, 90)))
        dc.DrawRectangle(win)
        dc.SetBrush(wx.Brush(wx.Colour(48, 84, 150)))
        dc.SetPen(wx.TRANSPARENT_PEN)
        dc.DrawRectangle(win.x, win.y, win.width, 24)
        _font(dc, 9, bold=True)
        dc.SetTextForeground(wx.WHITE)
        dc.DrawText(f.title, win.x + 8, win.y + 5)
        if self.frame.grid_on:
            dc.SetPen(wx.Pen(wx.Colour(210, 210, 205)))
            for gx in range(win.x + 12, win.x + win.width - 6, SNAP * 4):
                dc.DrawLine(gx, win.y + 24, gx, win.y + win.height - 6)
            for gy in range(win.y + 24, win.y + win.height - 6, SNAP * 4):
                dc.DrawLine(win.x + 12, gy, win.x + win.width - 6, gy)
        for ctrl in f.controls:
            self._draw_ctrl(dc, ctrl)
        sel = self.frame.selected
        if sel is not None:
            self.draw_selection(dc, sel)

    def draw_selection(self, dc, ctrl):
        dc.SetPen(wx.Pen(wx.Colour(0, 100, 220), 1, wx.PENSTYLE_SHORT_DASH))
        dc.SetBrush(wx.TRANSPARENT_BRUSH)
        dc.DrawRectangle(ctrl["x"] - 2, ctrl["y"] - 2,
                         ctrl["w"] + 4, ctrl["h"] + 4)
        dc.SetBrush(wx.BLACK_BRUSH)
        dc.SetPen(wx.BLACK_PEN)
        r = self.handle_rect(ctrl)
        dc.DrawRectangle(r.x, r.y, r.width, r.height)

    def _draw_ctrl(self, dc, c):
        x, y, w, h = c["x"], c["y"], c["w"], c["h"]
        t = c["type"]
        _font(dc, 9)
        dc.SetTextForeground(wx.Colour(30, 30, 30))
        if t == "label":
            dc.DrawText(c.get("text", ""), x, y + 3)
        elif t == "heading":
            _font(dc, 13, bold=True)
            dc.DrawText(c.get("text", ""), x, y + 2)
        elif t in ("textbox", "datepicker"):
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120)))
            dc.DrawRectangle(x, y, w, h)
            if t == "datepicker":
                dc.SetBrush(wx.Brush(wx.Colour(220, 220, 220)))
                dc.DrawRectangle(x + w - 16, y + 1, 15, h - 2)
                dc.SetBrush(wx.BLACK_BRUSH)
                dc.DrawPolygon(wx.PointList(
                    [wx.Point(x + w - 12, y + h // 2 - 2),
                     wx.Point(x + w - 6, y + h // 2 - 2),
                     wx.Point(x + w - 9, y + h // 2 + 2)]))
        elif t == "textarea":
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120)))
            dc.DrawRectangle(x, y, w, h)
        elif t == "button":
            dc.SetBrush(wx.Brush(wx.Colour(225, 225, 225)))
            dc.SetPen(wx.Pen(wx.Colour(110, 110, 110)))
            dc.DrawRectangle(x, y, w, h)
            label = c.get("text", "")
            tw, th = dc.GetTextExtent(label)
            dc.DrawText(label, x + (w - tw) // 2, y + (h - th) // 2)
        elif t in ("checkbox", "radio"):
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(110, 110, 110)))
            s = 14
            yy = y + (h - s) // 2
            if t == "checkbox":
                dc.DrawRectangle(x, yy, s, s)
            else:
                dc.DrawCircle(x + s // 2, yy + s // 2, s // 2)
            dc.DrawText(c.get("text", ""), x + s + 5, y + (h - 14) // 2)
        elif t == "dropdown":
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120)))
            dc.DrawRectangle(x, y, w, h)
            dc.SetBrush(wx.Brush(wx.Colour(220, 220, 220)))
            dc.DrawRectangle(x + w - 16, y + 1, 15, h - 2)
            dc.SetBrush(wx.BLACK_BRUSH)
            dc.DrawPolygon(wx.PointList(
                [wx.Point(x + w - 12, y + h // 2 - 2),
                 wx.Point(x + w - 6, y + h // 2 - 2),
                 wx.Point(x + w - 9, y + h // 2 + 2)]))
        elif t == "list":
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120)))
            dc.DrawRectangle(x, y, w, h)
            dc.SetPen(wx.LightGreyPen)
            for i in range(1, max(1, h // 18)):
                dc.DrawLine(x + 2, y + i * 18, x + w - 2, y + i * 18)
        elif t == "slider":
            cy = y + h // 2
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120), 3))
            dc.DrawLine(x, cy, x + w, cy)
            dc.SetBrush(wx.Brush(wx.Colour(200, 200, 200)))
            dc.SetPen(wx.Pen(wx.Colour(90, 90, 90)))
            dc.DrawRectangle(x + w // 3, cy - 8, 10, 16)
        elif t == "spinner":
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120)))
            dc.DrawRectangle(x, y, w, h)
            dc.DrawRectangle(x + w - 16, y + 1, 15, h // 2 - 1)
            dc.DrawRectangle(x + w - 16, y + h // 2, 15, h - h // 2 - 1)
        elif t == "progress":
            dc.SetBrush(wx.WHITE_BRUSH)
            dc.SetPen(wx.Pen(wx.Colour(120, 120, 120)))
            dc.DrawRectangle(x, y, w, h)
            dc.SetBrush(wx.Brush(wx.Colour(70, 120, 200)))
            dc.SetPen(wx.TRANSPARENT_PEN)
            dc.DrawRectangle(x + 2, y + 2, int((w - 4) * 0.45), h - 4)
        elif t == "separator":
            dc.SetPen(wx.Pen(wx.Colour(150, 150, 150)))
            dc.DrawLine(x, y + h // 2, x + w, y + h // 2)

    # ---- interaction ------------------------------------------------------
    def on_left_down(self, event):
        self.SetFocus()
        pos = event.GetPosition()
        sel = self.frame.selected
        if sel is not None and self.handle_rect(sel).Contains(pos):
            self.drag_mode = "resize"
            self.drag_start = pos
            self.drag_orig = (sel["w"], sel["h"])
            self.CaptureMouse()
            return
        ctrl = self.frame.form.hit_test(*pos)
        self.frame.select(ctrl)
        if ctrl is not None:
            self.drag_mode = "move"
            self.drag_start = pos
            self.drag_orig = (ctrl["x"], ctrl["y"])
            self.CaptureMouse()
        else:
            self.drag_mode = None
        self.Refresh()

    def on_motion(self, event):
        if not event.LeftIsDown() or self.drag_mode is None:
            self._update_cursor(event.GetPosition())
            return
        if not hasattr(self, "drag_orig") or self.drag_orig is None:
            return
        ctrl = self.frame.selected
        if ctrl is None:
            return
        pos = event.GetPosition()
        dx = self._snap(pos.x - self.drag_start.x)
        dy = self._snap(pos.y - self.drag_start.y)
        if self.drag_mode == "move":
            ctrl["x"] = max(0, self.drag_orig[0] + dx)
            ctrl["y"] = max(0, self.drag_orig[1] + dy)
        elif self.drag_mode == "resize":
            ctrl["w"] = max(MIN_SIZE, self.drag_orig[0] + dx)
            ctrl["h"] = max(8, self.drag_orig[1] + dy)
        self.frame.show_status()
        self.Refresh()

    def _snap(self, v):
        return int(round(v / SNAP)) * SNAP

    def _update_cursor(self, pos):
        sel = self.frame.selected
        if sel is not None and self.handle_rect(sel).Contains(pos):
            self.SetCursor(wx.Cursor(wx.CURSOR_SIZING))
        else:
            self.SetCursor(wx.CURSOR_ARROW if not hasattr(wx, "Cursor") else
                           wx.Cursor(wx.CURSOR_ARROW))

    def on_left_up(self, event):
        if self.HasCapture():
            self.ReleaseMouse()
        self.drag_mode = None
        self.drag_orig = None

    def on_dclick(self, event):
        ctrl = self.frame.form.hit_test(*event.GetPosition())
        if ctrl is not None:
            self.frame.edit_properties(ctrl)

    def on_key(self, event):
        key = event.GetKeyCode()
        ctrl = self.frame.selected
        if key in (wx.WXK_DELETE, wx.WXK_BACK) and ctrl is not None:
            self.frame.delete_selected()
            return
        if key == wx.WXK_ESCAPE:
            self.frame.select(None)
            return
        if ctrl is not None:
            step = event.ShiftDown() and 1 or SNAP
            moves = {wx.WXK_LEFT: (-step, 0), wx.WXK_RIGHT: (step, 0),
                     wx.WXK_UP: (0, -step), wx.WXK_DOWN: (0, step)}
            if key in moves:
                dx, dy = moves[key]
                ctrl["x"] = max(0, ctrl["x"] + dx)
                ctrl["y"] = max(0, ctrl["y"] + dy)
                self.frame.show_status()
                self.Refresh()
                return
        event.Skip()


class PropsDialog(wx.Dialog):
    def __init__(self, parent, ctrl):
        super().__init__(parent, title="Control properties — %s"
                         % ctrl["name"], size=(340, 320))
        self.ctrl = ctrl
        panel = wx.Panel(self)
        sizer = wx.FlexGridSizer(cols=2, gap=(8, 6))
        sizer.AddGrowableCol(1)

        def add(label, value):
            sizer.Add(wx.StaticText(panel, label=label), 0, wx.ALIGN_CENTRE_VERTICAL)
            field = wx.TextCtrl(panel, value=str(value))
            sizer.Add(field, 1, wx.EXPAND)
            return field

        self.name_f = add("Name", ctrl["name"])
        self.text_f = add("Text/caption", ctrl.get("text", ""))
        self.x_f = add("X", ctrl["x"])
        self.y_f = add("Y", ctrl["y"])
        self.w_f = add("Width", ctrl["w"])
        self.h_f = add("Height", ctrl["h"])
        self.items_f = add("Items (comma separated)",
                           ", ".join(ctrl.get("items", [])))

        buttons = self.CreateButtonSizer(wx.OK | wx.CANCEL)
        outer = wx.BoxSizer(wx.VERTICAL)
        outer.Add(sizer, 1, wx.ALL | wx.EXPAND, 12)
        outer.Add(buttons, 0, wx.ALIGN_CENTRE | wx.BOTTOM, 10)
        panel.SetSizer(outer)

    def apply(self):
        c = self.ctrl
        old_name = c["name"]
        new_name = self.name_f.GetValue().strip() or old_name
        frame = self.GetParent()
        form = frame.form
        if new_name != old_name:
            taken = {x["name"] for x in form.controls if x is not c}
            base, n = new_name, 1
            while new_name in taken:
                n += 1
                new_name = "%s%d" % (base, n)
            c["name"] = new_name
        c["text"] = self.text_f.GetValue()
        try:
            c["x"] = int(self.x_f.GetValue())
            c["y"] = int(self.y_f.GetValue())
            c["w"] = max(MIN_SIZE, int(self.w_f.GetValue()))
            c["h"] = max(8, int(self.h_f.GetValue()))
        except ValueError:
            pass
        if c["type"] in ("dropdown", "list"):
            c["items"] = [i.strip() for i in
                          self.items_f.GetValue().split(",") if i.strip()]
        frame.select(c)


class FormPropsDialog(wx.Dialog):
    def __init__(self, parent, form):
        super().__init__(parent, title="Form properties", size=(320, 220))
        self.form = form
        panel = wx.Panel(self)
        sizer = wx.FlexGridSizer(cols=2, gap=(8, 6))
        sizer.AddGrowableCol(1)
        sizer.Add(wx.StaticText(panel, label="Title"), 0,
                  wx.ALIGN_CENTRE_VERTICAL)
        self.title_f = wx.TextCtrl(panel, value=form.title)
        sizer.Add(self.title_f, 1, wx.EXPAND)
        sizer.Add(wx.StaticText(panel, label="Width"), 0,
                  wx.ALIGN_CENTRE_VERTICAL)
        self.w_f = wx.TextCtrl(panel, value=str(form.width))
        sizer.Add(self.w_f, 1, wx.EXPAND)
        sizer.Add(wx.StaticText(panel, label="Height"), 0,
                  wx.ALIGN_CENTRE_VERTICAL)
        self.h_f = wx.TextCtrl(panel, value=str(form.height))
        sizer.Add(self.h_f, 1, wx.EXPAND)
        self.center_f = wx.CheckBox(panel, label="Center on screen")
        self.center_f.SetValue(form.center)
        outer = wx.BoxSizer(wx.VERTICAL)
        outer.Add(sizer, 1, wx.ALL | wx.EXPAND, 12)
        outer.Add(self.center_f, 0, wx.LEFT | wx.BOTTOM, 12)
        outer.Add(self.CreateButtonSizer(wx.OK | wx.CANCEL), 0,
                  wx.ALIGN_CENTRE | wx.BOTTOM, 10)
        panel.SetSizer(outer)

    def apply(self):
        self.form.title = self.title_f.GetValue() or "My window"
        try:
            self.form.width = max(200, int(self.w_f.GetValue()))
            self.form.height = max(150, int(self.h_f.GetValue()))
        except ValueError:
            pass
        self.form.center = self.center_f.GetValue()


class CodeDialog(wx.Dialog):
    """Shows the generated SEPL source with copy/save, like Freeform's
    output window."""

    def __init__(self, parent, code, suggested="form_generated.se"):
        super().__init__(parent, title="Generated SEPL code",
                         size=(680, 560))
        panel = wx.Panel(self)
        self.code = code
        self.text = wx.TextCtrl(panel, value=code,
                                style=wx.TE_MULTILINE | wx.TE_READONLY
                                | wx.TE_DONTWRAP)
        self.text.SetFont(wx.Font(9, wx.FONTFAMILY_TELETYPE,
                                  wx.FONTSTYLE_NORMAL, wx.FONTWEIGHT_NORMAL))
        copy_btn = wx.Button(panel, label="Copy to clipboard")
        copy_btn.Bind(wx.EVT_BUTTON, self.on_copy)
        save_btn = wx.Button(panel, label="Save as .se...")
        save_btn.Bind(wx.EVT_BUTTON, self.on_save)
        close_btn = wx.Button(panel, wx.ID_CLOSE)
        close_btn.Bind(wx.EVT_BUTTON, lambda e: self.Close())
        outer = wx.BoxSizer(wx.VERTICAL)
        outer.Add(self.text, 1, wx.ALL | wx.EXPAND, 8)
        row = wx.BoxSizer(wx.HORIZONTAL)
        row.Add(copy_btn, 0, wx.RIGHT, 6)
        row.Add(save_btn, 0, wx.RIGHT, 6)
        row.Add(close_btn, 0)
        outer.Add(row, 0, wx.ALIGN_CENTRE | wx.BOTTOM, 10)
        panel.SetSizer(outer)
        self.suggested = suggested

    def on_copy(self, event):
        if wx.TheClipboard.Open():
            wx.TheClipboard.SetData(wx.TextDataObject(self.code))
            wx.TheClipboard.Close()

    def on_save(self, event):
        dlg = wx.FileDialog(self, "Save SEPL code", wildcard=
                            "SEPL files (*.se)|*.se|All files (*.*)|*.*",
                            style=wx.FD_SAVE | wx.FD_OVERWRITE_PROMPT)
        if dlg.ShowModal() == wx.ID_OK:
            path = dlg.GetPath()
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(self.code)


class DesignerFrame(wx.Frame):
    def __init__(self, form, path=None):
        super().__init__(
            None, title=self.title_for(form, path), size=(980, 640))
        self.form = form
        self.path = path
        self.selected = None
        self.grid_on = True
        self.modified = False

        self._make_menus()
        split = wx.SplitterWindow(self)
        palette_panel = wx.Panel(split)
        palette = wx.BoxSizer(wx.VERTICAL)
        palette.Add(wx.StaticText(palette_panel, label="Controls"),
                    0, wx.ALL, 6)
        for ctype, label, _w, _h, _t in PALETTE:
            btn = wx.Button(palette_panel, label=label)
            btn.Bind(wx.EVT_BUTTON,
                     lambda evt, t=ctype: self.add_control(t))
            palette.Add(btn, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 6)
        palette.AddStretchSpacer()
        palette.Add(wx.StaticText(
            palette_panel,
            label="Drag to move\nCorner = resize\nDbl-click = edit\n"
                  "Arrows nudge, Del removes"),
            0, wx.ALL, 8)
        palette_panel.SetSizer(palette)

        self.canvas = Canvas(split, self)
        split.SplitVertically(palette_panel, self.canvas, 130)
        split.SetMinimumPaneSize(110)

        self.status = self.CreateStatusBar(2)
        self.status.SetStatusWidths([-3, -1])
        self.show_status()
        self.Centre()
        self.canvas.SetFocus()

    @staticmethod
    def title_for(form, path):
        name = os.path.basename(path) if path else "untitled.seform"
        return "SEPL Form Designer - %s" % name

    def _make_menus(self):
        mb = wx.MenuBar()
        file_menu = wx.Menu()
        for label, kind, handler in [
            ("&New\tCtrl+N", "new", lambda e: self.on_new()),
            ("&Open...\tCtrl+O", "open", self.on_open),
            ("&Save\tCtrl+S", "save", self.on_save),
            ("Save &As...", "saveas", self.on_save_as),
        ]:
            item = file_menu.Append(-1, label, kind)
            self.Bind(wx.EVT_MENU, handler, item)
        file_menu.AppendSeparator()
        gen = file_menu.Append(-1, "&Produce SEPL code\tCtrl+G")
        self.Bind(wx.EVT_MENU, lambda e: self.on_generate(), gen)
        file_menu.AppendSeparator()
        quit_item = file_menu.Append(wx.ID_EXIT)
        self.Bind(wx.EVT_MENU, lambda e: self.Close(), quit_item)
        mb.Append(file_menu, "&File")

        form_menu = wx.Menu()
        props = form_menu.Append(-1, "&Form properties")
        self.Bind(wx.EVT_MENU,
                  lambda e: self.edit_form_props(), props)
        grid_item = form_menu.AppendCheckItem(-1, "&Snap grid visible")
        grid_item.Check(True)
        self.Bind(wx.EVT_MENU,
                  lambda e: self.toggle_grid(grid_item.IsChecked()),
                  grid_item)
        mb.Append(form_menu, "&Form")
        self.SetMenuBar(mb)

    # ---- actions ----------------------------------------------------------

    def select(self, ctrl):
        self.selected = ctrl
        self.show_status()
        self.canvas.Refresh()

    def show_status(self):
        if self.selected is None:
            self.SetStatusText("Ready - pick a control on the left", 0)
        else:
            c = self.selected
            self.SetStatusText(
                "%s '%s'  at %d, %d  size %d x %d"
                % (palette_label(c["type"]), c["name"],
                   c["x"], c["y"], c["w"], c["h"]), 0)
        self.SetStatusText("grid: %s" % ("on" if self.grid_on else "off"), 1)

    def add_control(self, ctype):
        ctrl = self.form.add_control(ctype)
        self.mark_modified()
        self.select(ctrl)

    def delete_selected(self):
        if self.selected is None:
            return
        self.form.controls.remove(self.selected)
        self.mark_modified()
        self.select(None)

    def edit_properties(self, ctrl):
        dlg = PropsDialog(self, ctrl)
        if dlg.ShowModal() == wx.ID_OK:
            dlg.apply()
            self.mark_modified()
        dlg.Destroy()

    def edit_form_props(self):
        dlg = FormPropsDialog(self, self.form)
        if dlg.ShowModal() == wx.ID_OK:
            dlg.apply()
            self.mark_modified()
            self.Refresh()
        dlg.Destroy()

    def toggle_grid(self, on):
        self.grid_on = on
        self.show_status()
        self.canvas.Refresh()

    def mark_modified(self):
        self.modified = True
        self.canvas.Refresh()

    def on_new(self):
        self.form = FormDoc()
        self.path = None
        self.selected = None
        self.modified = False
        self.SetTitle(self.title_for(self.form, None))
        self.canvas.Refresh()

    def on_open(self, event=None):
        dlg = wx.FileDialog(
            self, "Open form", wildcard="SEPL forms (*.seform)|*.seform|"
            "All files (*.*)|*.*", style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST)
        if dlg.ShowModal() == wx.ID_OK:
            path = dlg.GetPath()
            try:
                with open(path, encoding="utf-8") as fh:
                    self.form = form_from_text(fh.read())
                self.path = path
                self.selected = None
                self.modified = False
                self.SetTitle(self.title_for(self.form, path))
                self.canvas.Refresh()
            except (OSError, ValueError, IndexError) as exc:
                wx.MessageBox("Could not open form: %s" % exc,
                              "Error", wx.ICON_ERROR)
        dlg.Destroy()

    def on_save(self, event):
        if self.path is None:
            self.on_save_as(event)
            return
        self._write(self.path)

    def on_save_as(self, event=None):
        dlg = wx.FileDialog(
            self, "Save form", wildcard="SEPL forms (*.seform)|*.seform|"
            "All files (*.*)|*.*",
            style=wx.FD_SAVE | wx.FD_OVERWRITE_PROMPT)
        if dlg.ShowModal() == wx.ID_OK:
            path = dlg.GetPath()
            if not path.endswith(".seform"):
                path += ".seform"
            self.path = path
            self.SetTitle(self.title_for(self.form, path))
            self._write(path)
        dlg.Destroy()

    def _write(self, path):
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(form_to_text(self.form))
        self.modified = False

    def on_generate(self):
        code = generate_sepl(self.form)
        suggested = "form.se"
        if self.path:
            suggested = os.path.splitext(
                os.path.basename(self.path))[0] + ".se"
        dlg = CodeDialog(self, code, suggested)
        dlg.ShowModal()
        dlg.Destroy()

    def show_generated_error(self, message):
        wx.MessageBox(message, "Error", wx.ICON_ERROR)


def run(args=None):
    """Entry point for `python sepl.py --designer [form.seform]`."""
    args = list(args or [])
    form = FormDoc()
    path = None
    if args:
        path = args[0]
        try:
            with open(path, encoding="utf-8") as fh:
                form = form_from_text(fh.read())
        except (OSError, ValueError, IndexError) as exc:
            print("Could not open form %s: %s" % (path, exc),
                  file=sys.stderr)
            return 1
    app = wx.App(False)
    frame = DesignerFrame(form, path)
    frame.Show()
    app.MainLoop()
    return 0


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
