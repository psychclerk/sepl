//! eframe application: renders the SEPL GUI model and dispatches events.

use std::rc::Rc;

use eframe::egui;

use crate::state::*;
use crate::{markdown, EguiHost, HOST_CELL};

pub struct SeplApp {
    pub host: Rc<EguiHost>,
}

pub fn run_app(_host: &EguiHost) {
    let host = HOST_CELL.with(|h| h.borrow().clone())
        .expect("run_app is only called with an installed host");
    let (title, size) = {
        let st = host.state.borrow();
        let main = st.windows.get(&st.current_window)
            .or_else(|| st.window_order.first().and_then(|k| st.windows.get(k)));
        match main {
            Some(w) => (w.title.clone(), w.size),
            None => ("SEPL".into(), (900.0, 640.0)),
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([size.0, size.1]),
        ..Default::default()
    };
    let app = SeplApp { host };
    let _ = eframe::run_native("SEPL", options, Box::new(|_cc| Ok(Box::new(app))));
    let host_rc = HOST_CELL.with(|h| h.borrow().clone())
        .expect("egui host installed");
    let mut st = host_rc.state.borrow_mut();
    st.running = false;
    st.exit_requested = false;
}

impl eframe::App for SeplApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(theme) = self.host.state.borrow_mut().pending_theme.take() {
            match theme.as_str() {
                "dark" => ctx.set_visuals(egui::Visuals::dark()),
                "light" => ctx.set_visuals(egui::Visuals::light()),
                _ => {}
            }
        }
        let open = self.host.state.borrow().open_windows();
        for name in open {
            self.render_window(ctx, &name);
        }
        let alive = self.host.state.borrow().open_windows();
        if alive.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl SeplApp {
    fn render_window(&mut self, ctx: &egui::Context, key: &str) {
        let (title, size, pos, bg, centered) = {
            let st = self.host.state.borrow();
            match st.windows.get(key) {
                Some(w) => (w.title.clone(), w.size, w.pos, w.bg, w.centered),
                None => return,
            }
        };
        let mut open = true;
        let mut win = egui::Window::new(egui::RichText::new(title.clone()))
            .id(egui::Id::new(key))
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_size([size.0, size.1])
            .default_pos(if centered { [80.0, 60.0] } else { [80.0, 60.0] });
        if let Some((x, y)) = pos {
            win = win.current_pos([x, y]);
        }
        let frame = egui::Frame::default().fill(match bg {
            Some([r, g, b]) => egui::Color32::from_rgb(r, g, b),
            None => ctx.style().visuals.panel_fill,
        });
        win = win.frame(frame);
        win.show(ctx, |ui| {
            self.render_chrome(ui, ctx, key);
        });
        if !open {
            self.user_closed_window(key);
        }
    }

    fn user_closed_window(&mut self, key: &str) {
        self.host.state.borrow_mut().cancel_close = false;
        dispatch(self.host.as_ref(), key, "closed");
        let veto = self.host.state.borrow().cancel_close;
        if !veto {
            close_window(self.host.as_ref(), key);
        } else {
            self.host.state.borrow_mut().windows.get_mut(key)
                .map(|w| w.shown = true);
        }
    }

    fn render_chrome(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, key: &str) {
        let (menus, toolbar, statusbar, root) = {
            let st = self.host.state.borrow();
            let w = match st.windows.get(key) {
                Some(w) => w,
                None => return,
            };
            (w.menus.clone(), w.toolbar.clone(), w.statusbar.clone(),
             w.root_layout.clone())
        };
        if !menus.is_empty() {
            egui::menu::bar(ui, |ui| {
                for m in &menus {
                    self.render_menu(ui, m);
                }
            });
        }
        if let Some(tb) = toolbar {
            egui::TopBottomPanel::top(egui::Id::new((key.to_string(), "tb"))).show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    for t in &tb.tools {
                        match t {
                            ToolEntry::Button(label, id) => {
                                if ui.small_button(label.clone()).clicked() {
                                    dispatch_menu(self.host.as_ref(), *id);
                                }
                            }
                            ToolEntry::Separator => {
                                ui.separator();
                            }
                        }
                    }
                });
            });
        }
        if let Some(sb_name) = statusbar {
            let sb = self.host.state.borrow().statusbars.get(&sb_name).cloned();
            if let Some(sb) = sb {
                egui::TopBottomPanel::bottom(egui::Id::new((key.to_string(), "sb")))
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            let n = sb.parts.max(1);
                            for i in 0..n {
                                let text = sb.texts.get(i).cloned().unwrap_or_default();
                                ui.add(egui::Label::new(egui::RichText::new(text).small()));
                                if i + 1 < n {
                                    ui.separator();
                                }
                            }
                        });
                    });
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(6.0))
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(r) = root {
                        self.render_layout(ui, ctx, &r);
                    }
                });
            });
    }

    fn render_menu(&mut self, ui: &mut egui::Ui, m: &MenuTop) {
        ui.menu_button(m.label.clone(), |ui| {
            self.render_menu_items(ui, m);
        });
    }

    fn render_menu_items(&mut self, ui: &mut egui::Ui, m: &MenuTop) {
        for item in &m.items {
            match item {
                MenuItem::Item { label, id } => {
                    if ui.button(label.clone()).clicked() {
                        ui.close_menu();
                        dispatch_menu(self.host.as_ref(), *id);
                    }
                }
                MenuItem::Separator => {
                    ui.separator();
                }
                MenuItem::Sub { id } => {
                    let sub = self.host.state.borrow().submenus.get(id).cloned();
                    if let Some(sub) = sub {
                        ui.menu_button(sub.label.clone(), |ui| {
                            self.render_menu_items(ui, &sub);
                        });
                    }
                }
            }
        }
    }

    fn render_layout(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, key: &str) {
        let (kind, children, open) = {
            let st = self.host.state.borrow();
            match st.layouts.get(key) {
                Some(l) => (l.kind.clone(), l.children.clone(), l.open),
                None => return,
            }
        };
        if !open {
            return;
        }
        match kind.as_str() {
            "row" | "horizontal" => {
                ui.horizontal(|ui| {
                    for c in &children {
                        self.render_child(ui, ctx, c);
                    }
                });
            }
            "tab" => {
                let pages = self.host.state.borrow().tab_order.get(key).cloned()
                    .unwrap_or_default();
                if pages.is_empty() {
                    return;
                }
                let sel = self.host.state.borrow().tab_selected.get(key).copied().unwrap_or(0)
                    .min(pages.len().saturating_sub(1));
                let mut new_sel = sel;
                ui.horizontal(|ui| {
                    for (i, page) in pages.iter().enumerate() {
                        let label = self.host.state.borrow().tab_labels.get(page).cloned()
                            .unwrap_or_default();
                        if ui.selectable_label(i == sel, label).clicked() {
                            new_sel = i;
                        }
                    }
                });
                self.host.state.borrow_mut().tab_selected.insert(key.to_string(), new_sel);
                ui.separator();
                self.render_layout(ui, ctx, &pages[new_sel]);
            }
            "grid" | "table" => {
                egui::Grid::new(egui::Id::new(key)).num_columns(2).spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        let mut in_row = false;
                        for c in &children {
                            match c {
                                LayoutChild::Separator => {
                                    if in_row { ui.end_row(); in_row = false; }
                                    ui.separator();
                                    ui.end_row();
                                }
                                other => {
                                    self.render_child(ui, ctx, other);
                                    in_row = true;
                                    if ui.available_width() < 300.0 {
                                        ui.end_row();
                                        in_row = false;
                                    }
                                }
                            }
                        }
                        if in_row { ui.end_row(); }
                    });
            }
            _ => {
                ui.vertical(|ui| {
                    for c in &children {
                        self.render_child(ui, ctx, c);
                    }
                });
            }
        }
    }

    fn render_child(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, child: &LayoutChild) {
        match child {
            LayoutChild::Separator => {
                ui.separator();
            }
            LayoutChild::Layout(key) => {
                self.render_layout(ui, ctx, key);
            }
            LayoutChild::Widget(key) => {
                self.render_widget(ui, ctx, key);
            }
        }
    }

    fn render_widget(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, key: &str) {
        let (kind, align) = {
            let st = self.host.state.borrow();
            match st.widgets.get(key) {
                Some(w) => (w.kind.clone(), w.align.clone()),
                None => return,
            }
        };
        let host = self.host.clone();
        match kind.as_str() {
            "heading" => {
                let (text, fg, _font) = widget_look(&host, key);
                let mut rt = egui::RichText::new(text).heading();
                if let Some(fg) = fg { rt = rt.color(color32(fg)); }
                ui.add(egui::Label::new(rt));
            }
            "label" => {
                let (text, fg, font) = widget_look(&host, key);
                let mut rt = egui::RichText::new(text);
                if let Some(f) = &font {
                    rt = apply_font(rt, f);
                }
                if let Some(fg) = fg { rt = rt.color(color32(fg)); }
                ui.add(egui::Label::new(rt));
            }
            "button" => {
                let (text, fg, _) = widget_look(&host, key);
                let mut rt = egui::RichText::new(text);
                if let Some(fg) = fg { rt = rt.color(color32(fg)); }
                if ui.button(rt).clicked() {
                    dispatch(host.as_ref(), key, "clicked");
                }
            }
            "checkbox" => {
                let (text, _, _) = widget_look(&host, key);
                let mut checked = host.state.borrow().widgets.get(key)
                    .map(|w| w.checked).unwrap_or(false);
                if ui.checkbox(&mut checked, text).changed() {
                    host.state.borrow_mut().widgets.get_mut(key)
                        .map(|w| w.checked = checked);
                    dispatch(host.as_ref(), key, "changed");
                }
            }
            "textbox" => {
                let mut text = host.state.borrow().widgets.get(key)
                    .map(|w| w.text.clone()).unwrap_or_default();
                let before = text.clone();
                let out = egui::TextEdit::singleline(&mut text)
                    .id(egui::Id::new(key)).desired_width(240.0).show(ui);
                if out.response.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    dispatch(host.as_ref(), key, "entered");
                }
                if text != before {
                    host.state.borrow_mut().widgets.get_mut(key)
                        .map(|w| w.text = text.clone());
                    dispatch(host.as_ref(), key, "changed");
                }
                apply_pending_edit(ui.ctx(), &host, key, &out, &mut text);
                if text != before {
                    host.state.borrow_mut().widgets.get_mut(key)
                        .map(|w| w.text = text.clone());
                }
                snapshot_edit_state(&host, key, out.cursor_range.clone(), &text);
            }
            "textarea" | "codeeditor" => {
                let mut text = host.state.borrow().widgets.get(key)
                    .map(|w| w.text.clone()).unwrap_or_default();
                let before = text.clone();
                let is_code = kind == "codeeditor";
                let mut te = egui::TextEdit::multiline(&mut text)
                    .id(egui::Id::new(key)).desired_width(f32::INFINITY);
                if is_code {
                    te = te.font(egui::TextStyle::Monospace);
                }
                let out = te.show(ui);
                apply_pending_edit(ui.ctx(), &host, key, &out, &mut text);
                if text != before {
                    push_history(&host, key, &before);
                    host.state.borrow_mut().widgets.get_mut(key)
                        .map(|w| w.text = text.clone());
                    dispatch(host.as_ref(), key, "changed");
                }
                snapshot_edit_state(&host, key, out.cursor_range.clone(), &text);
            }
            "slider" => {
                let mut num = host.state.borrow().widgets.get(key)
                    .map(|w| w.num).unwrap_or(0.0);
                let (min, max) = host.state.borrow().widgets.get(key)
                    .map(|w| (w.min, w.max)).unwrap_or((0.0, 100.0));
                if ui.add(egui::Slider::new(&mut num, min..=max)).changed() {
                    host.state.borrow_mut().widgets.get_mut(key)
                        .map(|w| w.num = num);
                    dispatch(host.as_ref(), key, "changed");
                }
            }
            "spinner" => {
                let mut num = host.state.borrow().widgets.get(key)
                    .map(|w| w.num).unwrap_or(0.0);
                let (min, max) = host.state.borrow().widgets.get(key)
                    .map(|w| (w.min, w.max)).unwrap_or((0.0, 10.0));
                ui.horizontal(|ui| {
                    if ui.button("-").clicked() {
                        num = (num - 1.0).max(min);
                        host.state.borrow_mut().widgets.get_mut(key)
                            .map(|w| w.num = num);
                        dispatch(host.as_ref(), key, "changed");
                    }
                    if ui.add(egui::DragValue::new(&mut num)
                        .speed(1.0).range(min..=max)).changed() {
                        host.state.borrow_mut().widgets.get_mut(key)
                            .map(|w| w.num = num);
                        dispatch(host.as_ref(), key, "changed");
                    }
                    if ui.button("+").clicked() {
                        num = (num + 1.0).min(max);
                        host.state.borrow_mut().widgets.get_mut(key)
                            .map(|w| w.num = num);
                        dispatch(host.as_ref(), key, "changed");
                    }
                });
            }
            "progressbar" => {
                let (num, min, max) = host.state.borrow().widgets.get(key)
                    .map(|w| (w.num, w.min, w.max)).unwrap_or((0.0, 0.0, 100.0));
                let frac = if max > min { ((num - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
                ui.add(egui::ProgressBar::new(frac as f32).show_percentage());
            }
            "dropdown" => {
                let (items, selected) = host.state.borrow().widgets.get(key)
                    .map(|w| (w.items.clone(), w.selected)).unwrap_or((vec![], -1));
                let current = items.get(selected.max(0) as usize).cloned().unwrap_or_default();
                egui::ComboBox::from_id_salt(key)
                    .selected_text(current.clone())
                    .show_ui(ui, |ui| {
                        for (i, item) in items.iter().enumerate() {
                            if ui.selectable_label(i as i32 == selected, item.clone()).clicked() {
                                host.state.borrow_mut().widgets.get_mut(key)
                                    .map(|w| w.selected = i as i32);
                                dispatch(host.as_ref(), key, "changed");
                            }
                        }
                    });
            }
            "list" => {
                let (items, selected) = host.state.borrow().widgets.get(key)
                    .map(|w| (w.items.clone(), w.selected)).unwrap_or((vec![], -1));
                egui::ScrollArea::vertical().max_height(140.0)
                    .show(ui, |ui| {
                        for (i, item) in items.iter().enumerate() {
                            if ui.selectable_label(i as i32 == selected, item.clone()).clicked() {
                                host.state.borrow_mut().widgets.get_mut(key)
                                    .map(|w| w.selected = i as i32);
                                dispatch(host.as_ref(), key, "selected");
                                dispatch(host.as_ref(), key, "changed");
                            }
                        }
                    });
            }
            "listview" => {
                let (columns, rows, selected_row) = host.state.borrow().widgets.get(key)
                    .map(|w| (w.columns.clone(), w.rows.clone(), w.selected))
                    .unwrap_or((vec![], vec![], -1));
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    egui::Grid::new(egui::Id::new((key.to_string(), "lv")))
                        .num_columns(columns.len().max(1)).striped(true)
                        .show(ui, |ui| {
                            if !columns.is_empty() {
                                for c in &columns {
                                    ui.strong(c.clone());
                                }
                                ui.end_row();
                            }
                            for (ri, row) in rows.iter().enumerate() {
                                for cell in row {
                                    ui.label(cell.clone());
                                }
                                let _ = ri;
                                ui.end_row();
                            }
                        });
                });
                let _ = selected_row;
            }
            "tree" => {
                let tree = host.state.borrow().widgets.get(key)
                    .map(|w| w.tree.clone()).unwrap_or_default();
                let sel_key = egui::Id::new((key.to_string(), "treesel"));
                let mut selected = ctx.data_mut(|d| {
                    d.get_temp::<String>(sel_key).unwrap_or_default()
                });
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for (i, node) in tree.iter().enumerate() {
                        render_tree_node(ui, ctx, sel_key, &mut selected,
                                        node, &[i], key, &host);
                    }
                });
            }
            "tab" => {
                // A bare notebook renders its pages through the "tab" layout.
                let pages = host.state.borrow().tab_order.get(key).cloned()
                    .unwrap_or_default();
                if !pages.is_empty() {
                    self.render_layout(ui, ctx, key);
                }
            }
            "image" => {
                let img_path = host.state.borrow().widgets.get(key)
                    .and_then(|w| w.image.clone());
                if let Some(path) = img_path {
                    match load_texture(ctx, &host, &path) {
                        Some(tex) => {
                            let image = egui::Image::new(&tex);
                            if align.as_deref() == Some("center") {
                                ui.with_layout(egui::Layout::top_down_justified(egui::Align::Center)
                                    .with_cross_align(egui::Align::Center), |ui| {
                                        ui.add(image);
                                    });
                            } else {
                                ui.add(image);
                            }
                        }
                        None => {
                            ui.label(egui::RichText::new(format!("[image: {}]", path))
                                .weak());
                        }
                    }
                }
            }
            "markdownviewer" => {
                let text = host.state.borrow().widgets.get(key)
                    .map(|w| w.text.clone()).unwrap_or_default();
                markdown::render(ui, &text);
            }
            "webview" => {
                let text = host.state.borrow().widgets.get(key)
                    .map(|w| w.text.clone()).unwrap_or_default();
                let note = if text.starts_with("http://") || text.starts_with("https://") {
                    format!("[web view: {}]", text)
                } else {
                    "[web view not supported in the egui backend]".to_string()
                };
                egui::Frame::default().stroke(egui::Stroke::new(1.0_f32, egui::Color32::GRAY))
                    .inner_margin(10.0).show(ui, |ui| {
                        ui.label(egui::RichText::new(note).weak());
                    });
            }
            "treebranch" | "listcolumn" | "listrow" => {}
            _ => {}
        }
    }
}

fn widget_look(host: &EguiHost, key: &str) -> (String, Option<[u8; 3]>, Option<FontSpec>) {
    let st = host.state.borrow();
    match st.widgets.get(key) {
        Some(w) => (w.text.clone(), w.fg, w.font.clone()),
        None => (String::new(), None, None),
    }
}

fn color32(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

fn apply_font(rt: egui::RichText, f: &FontSpec) -> egui::RichText {
    let mut rt = rt;
    if let Some(size) = f.size {
        rt = rt.size(size);
    }
    if f.bold {
        rt = rt.strong();
    }
    if f.italic {
        rt = rt.italics();
    }
    if let Some(fam) = &f.family {
        if fam.to_ascii_lowercase().contains("mono")
            || fam.to_ascii_lowercase().contains("consol") {
            rt = rt.family(egui::FontFamily::Monospace);
        }
    }
    rt
}

fn push_history(host: &EguiHost, key: &str, before: &str) {
    let mut st = host.state.borrow_mut();
    if let Some(w) = st.widgets.get_mut(key) {
        w.history.push(before.to_string());
        if w.history.len() > 100 {
            w.history.remove(0);
        }
        w.redo.clear();
    }
}

fn render_tree_node(ui: &mut egui::Ui, ctx: &egui::Context, sel_key: egui::Id,
                    selected: &mut String, node: &TreeNode, path: &[usize],
                    tree_key: &str, host: &EguiHost) {
    let id = path.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("/");
    if node.children.is_empty() {
        if ui.selectable_label(*selected == id, node.label.clone()).clicked() {
            *selected = id.clone();
            ctx.data_mut(|d| d.insert_temp(sel_key, id.clone()));
            dispatch(host, tree_key, "selected");
        }
    } else {
        egui::CollapsingHeader::new(egui::RichText::new(node.label.clone()))
            .id_salt((tree_key.to_string(), "br", id.clone()))
            .default_open(false)
            .show(ui, |ui| {
                for (i, child) in node.children.iter().enumerate() {
                    let mut p = path.to_vec();
                    p.push(i);
                    render_tree_node(ui, ctx, sel_key, selected, child, &p,
                                     tree_key, host);
                }
            });
    }
}

fn load_texture(ctx: &egui::Context, host: &EguiHost, path: &str) -> Option<egui::TextureHandle> {
    if let Some(t) = host.state.borrow().textures.get(path) {
        return Some(t.clone());
    }
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let pixels = rgba.into_raw();
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
    let tex = ctx.load_texture(path, color, egui::TextureOptions::default());
    host.state.borrow_mut().textures.insert(path.to_string(), tex.clone());
    Some(tex)
}

fn snapshot_edit_state(host: &EguiHost, key: &str,
                       range: Option<egui::text::CursorRange>, text: &str) {
    let (sel, caret) = match range {
        Some(r) => {
            let a = r.secondary.ccursor.index;
            let b = r.primary.ccursor.index;
            let (s, e) = if a <= b { (a, b) } else { (b, a) };
            let sel_text: String = text.chars().skip(s).take(e - s).collect();
            let before: String = text.chars().take(b).collect();
            let line = before.matches('\n').count() + 1;
            let col = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
            (sel_text, (line, col))
        }
        None => (String::new(), (1, 1)),
    };
    let mut st = host.state.borrow_mut();
    st.selection_snapshot.insert(key.to_string(), sel);
    st.caret_snapshot.insert(key.to_string(), caret);
}

fn apply_pending_edit(ctx: &egui::Context, host: &EguiHost, key: &str,
                      out: &egui::widgets::text_edit::TextEditOutput, text: &mut String) {
    let op = host.state.borrow_mut().pending_edit.remove(key);
    match op {
        Some(EditOp::SelectAll) => {
            #[allow(deprecated)]
            if let Some(mut st) = egui::widgets::text_edit::TextEditState::load(ctx, out.response.id) {
                let len = text.chars().count();
                #[allow(deprecated)]
                st.set_ccursor_range(Some(egui::text::CCursorRange {
                    primary: egui::text::CCursor::new(len),
                    secondary: egui::text::CCursor::new(0),
                }));
                st.store(ctx, out.response.id);
                ctx.request_repaint();
            }
        }
        Some(EditOp::Copy) => {
            let sel_text = match out.cursor_range.clone() {
                Some(r) => {
                    let a = r.secondary.ccursor.index;
                    let b = r.primary.ccursor.index;
                    let (s, e) = if a <= b { (a, b) } else { (b, a) };
                    text.chars().skip(s).take(e - s).collect::<String>()
                }
                None => text.clone(),
            };
            ctx.copy_text(sel_text);
        }
        Some(EditOp::Cut) => {
            if let Some(r) = out.cursor_range.clone() {
                let a = r.secondary.ccursor.index;
                let b = r.primary.ccursor.index;
                let (s, e) = if a <= b { (a, b) } else { (b, a) };
                let sel_text: String = text.chars().skip(s).take(e - s).collect();
                ctx.copy_text(sel_text);
                let mut t = String::new();
                for (i, c) in text.chars().enumerate() {
                    if i < s || i >= e { t.push(c); }
                }
                *text = t;
            } else {
                ctx.copy_text(text.clone());
                text.clear();
            }
        }
        Some(EditOp::Paste) => {
            if let Ok(clip) = paste_clipboard() {
                text.push_str(&clip);
            }
        }
        None => {}
    }
}

fn paste_clipboard() -> Result<String, ()> {
    #[cfg(feature = "clipboard")]
    {
        arboard::Clipboard::new().and_then(|mut c| c.get_text()).map_err(|_| ())
    }
    #[cfg(not(feature = "clipboard"))]
    Err(())
}
