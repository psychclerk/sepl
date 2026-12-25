//! The SEPL registry as RapidR's `Store` and `Program`: the kernel reads
//! components, their properties and their children from it; the glue's
//! events fire SEPL's handlers through it.

use rapidr_ui_kernel::components::form::Container;
use rapidr_ui_kernel::store::Store;
use rapidr_value::layout::Constraints;
use rapidr_value::objects::font::Font;
use rapidr_value::{v_bool, v_int, v_str, Value};

use crate::with_state;
use rapidr_ui_app::file_dialog::Request;
use rapidr_ui_app::windows::ScriptInput;

// ---------------------------------------------------------------------------
// the kernel's view of the components
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct SeplStore;

fn dialog<R>(id: &str, f: impl FnOnce(&dyn Store) -> R) -> Option<R> {
    if !rapidr_ui_kernel::dialogs::is_dialog(id) {
        return None;
    }
    rapidr_ui_app::dialogs::with_store(id, f)
}

impl Store for SeplStore {
    fn get(&self, id: &str, prop: &str) -> Value {
        if let Some(v) = dialog(id, |s| s.get(id, prop)) {
            return v;
        }
        let key = id.to_ascii_lowercase();
        let p = prop.to_ascii_lowercase();
        with_state(|st| {
            // a window's caption is its title
            if p == "caption" {
                if let Some(w) = st.windows.get(&key) {
                    return v_str(&w.title);
                }
            }
            if let Some(v) = st.get_prop(&key, &p) {
                return v;
            }
            match p.as_str() {
                "visible" => v_bool(true),
                "enabled" => v_bool(true),
                "parent" => v_str(st.parent.get(&key).map(|s| s.as_str()).unwrap_or("")),
                _ => Value::Null,
            }
        }).unwrap_or(Value::Null)
    }

    fn type_of(&self, id: &str) -> String {
        if let Some(t) = dialog(id, |s| s.type_of(id)) {
            return t;
        }
        with_state(|st| st.comp_type_of(id).unwrap_or("").to_string())
            .unwrap_or_default()
    }

    fn children(&self, id: &str) -> Vec<(String, String)> {
        if let Some(c) = dialog(id, |s| s.children(id)) {
            return c;
        }
        let key = id.to_ascii_lowercase();
        with_state(|st| {
            let mut out: Vec<(String, String)> = Vec::new();
            // a form's children: every component whose parent is this form,
            // in creation order
            if st.windows.contains_key(&key) {
                for cid in &st.order {
                    if st.parent.get(cid).map(|p| p.as_str()) == Some(key.as_str()) {
                        if let Some(t) = st.comp_type.get(cid) {
                            out.push((cid.clone(), t.to_string()));
                        }
                    }
                }
                return out;
            }
            for cid in &st.order {
                if st.parent.get(cid).map(|p| p.as_str()) == Some(key.as_str()) {
                    if let Some(t) = st.comp_type.get(cid) {
                        out.push((cid.clone(), t.to_string()));
                    }
                }
            }
            out
        }).unwrap_or_default()
    }

    fn font(&self, _id: &str) -> Font {
        Font::default()
    }
}

// ---------------------------------------------------------------------------
// the glue's view: Program + Windows (Rt)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Rt;

impl rapidr_ui_app::Program for Rt {
    fn get(self, id: &str, prop: &str) -> Value {
        SeplStore.get(id, prop)
    }

    fn set(self, id: &str, prop: &str, value: Value) {
        with_state(|st| st.set_prop(id, prop, value));
        rapidr_ui_app::windows::invalidate();
    }

    fn store(self, id: &str, prop: &str, value: Value) {
        with_state(|st| st.set_prop(id, prop, value));
    }

    fn type_of(self, id: &str) -> String {
        SeplStore.type_of(id)
    }

    fn children(self, id: &str) -> Vec<(String, String)> {
        SeplStore.children(id)
    }

    fn form_of(self, id: &str) -> Option<String> {
        let key = id.to_ascii_lowercase();
        with_state(|st| {
            if st.windows.contains_key(&key) {
                return Some(key.clone());
            }
            // walk up the parents
            let mut cur = key.clone();
            for _ in 0..32 {
                let parent = st.parent.get(&cur)?.clone();
                if st.windows.contains_key(&parent) {
                    return Some(parent);
                }
                cur = parent;
            }
            None
        }).flatten()
    }

    fn flag(self, id: &str, prop: &str, default: bool) -> bool {
        match SeplStore.get(id, prop) {
            Value::Null => default,
            v => v.to_bool(),
        }
    }

    fn fire(self, id: &str, event: &str) {
        let key = id.to_ascii_lowercase();
        let ev = event.to_ascii_lowercase();
        // a menu item's click first (menu items are components too)
        if ev == "onclick" {
            let entry = with_state(|st| {
                st.menu_handlers.get(&key)
                    .map(|(l, pid, b)| (l.clone(), *pid, b.clone()))
            }).flatten();
            if let Some((label, pid, body)) = entry {
                if let Some(interp) = sepl_vm::interpreter_by_id(pid) {
                    with_state(|st| st.last_menu_label = label);
                    crate::run_handler(&interp, &body);
                }
                return;
            }
        }
        // components: "clicked" / "changed" / "entered" / "closed"
        let sepl_event = match ev.as_str() {
            "onclick" => "clicked",
            "onchange" => "changed",
            "onclose" => "closed",
            other => other,
        };
        crate::fire_handler(&key, sepl_event);
    }

    fn fire_args(self, _id: &str, _event: &str, _args: &[Value]) {
        // SEPL handlers take no arguments
    }

    fn fire_then(self, id: &str, event: &str, args: &[Value], then: rapidr_ui_app::program::Then) {
        use rapidr_value::events::CA_HIDE;
        self.fire(id, event);
        // OnClose's Action: SEPL's "cancel the close" keeps the window
        let action = if event.eq_ignore_ascii_case("onclose")
            && with_state(|st| st.cancel_close.get()).unwrap_or(false)
        {
            0 // CloseAction::Stay
        } else {
            args.first().map(|v| v.to_i64()).unwrap_or(CA_HIDE)
        };
        then(&[v_int(action)]);
    }

    fn has_handler(self, id: &str, event: &str) -> bool {
        let key = id.to_ascii_lowercase();
        let ev = match event.to_ascii_lowercase().as_str() {
            "onclick" => "clicked".to_string(),
            "onchange" => "changed".to_string(),
            "onclose" => "closed".to_string(),
            other => other.to_string(),
        };
        if ev == "onclick" {
            return with_state(|st| st.menu_handlers.contains_key(&key)).unwrap_or(false);
        }
        with_state(|st| st.handlers.contains_key(&(key, ev))).unwrap_or(false)
    }

    fn in_host_callback(self) -> bool {
        false
    }

    fn quietly(self, f: &mut dyn FnMut()) {
        f();
    }

    fn constraints(self, _form: &str) -> Constraints {
        Constraints::default()
    }

    fn client_changed(self, form: &str) {
        let key = form.to_ascii_lowercase();
        crate::controls::relayout_window_pub(&key);
        rapidr_ui_app::windows::invalidate();
    }

    fn container(self, _action: Container) {}
}

impl rapidr_ui_app::Windows for Rt {
    fn start(self) {
        crate::ensure_host();
    }

    fn started(self) -> bool {
        crate::with_kern(|_| ()).is_some()
    }

    fn flush(self) {
        crate::with_kern(|k| crate::sync_desk(k));
    }

    fn dispatch_pending(self) {
        // (the facade dispatches after each pump; nothing queued here)
    }

    fn headless(self) -> bool {
        crate::with_kern(|k| k.host.headless()).unwrap_or(true)
    }

    fn forced_scale(self) -> Option<f64> {
        None
    }

    fn window_scale(self, _form: &str) -> Option<f64> {
        None
    }

    fn screen(self) -> (i64, i64) {
        crate::with_kern(|k| k.host.screen()).unwrap_or((1280, 800))
    }

    fn work_area(self) -> (i64, i64) {
        crate::with_kern(|k| k.host.work_area()).unwrap_or((1280, 800))
    }

    fn menu_in_window(self) -> bool {
        true
    }

    fn stacking(self) -> Vec<String> {
        crate::with_kern(|k| {
            let mut forms: Vec<(u64, String)> = k.desk.forms.iter()
                .filter(|(_, f)| f.shown)
                .map(|(name, f)| (f.z, name.clone()))
                .collect();
            forms.sort_by_key(|(z, _)| *z);
            forms.into_iter().map(|(_, name)| name).collect()
        }).unwrap_or_default()
    }

    fn place_of(self, _comp: &str) -> Option<(String, (i64, i64))> {
        None
    }

    fn system_resized(self, form: &str, inside: (i64, i64), _at: (i64, i64)) {
        let key = form.to_ascii_lowercase();
        with_state(|st| {
            if let Some(wst) = st.windows.get_mut(&key) {
                wst.last_w = inside.0 as i32;
                wst.last_h = inside.1 as i32;
                st.set_prop(&key, "width", v_int(inside.0));
                st.set_prop(&key, "height", v_int(inside.1));
            }
        });
        crate::controls::relayout_window_pub(&key);
        rapidr_ui_app::windows::invalidate();
    }

    fn open_popup(self, _form: &str, _menu: &str, _x: i64, _y: i64, _program: bool) {}

    fn open_dialog(self, id: &str, title: &str, size: (i64, i64)) {
        use rapidr_ui_kernel::frame::Frame;
        let (sw, sh) = self.screen();
        let (fw, fh) = rapidr_value::layout::form_frame(3);
        let spec = rapidr_ui_app::desktop::WindowSpec {
            title: title.to_string(),
            size,
            position: Some(((sw - size.0 - fw) / 2, (sh - size.1 - fh) / 2)),
            border: true,
            no_caption: false,
            icon: None,
            frame: Frame { resizable: false, close: true, minimize: false, maximize: false },
            state: 0,
            modified: false,
            ..Default::default()
        };
        crate::with_kern(|k| {
            k.desk.ensure_form(&SeplStore, id, false, spec);
            k.desk.show(id);
        });
    }

    fn close_dialog(self, id: &str) {
        crate::with_kern(|k| k.desk.forget(id));
    }

    fn ask_files(self, id: u64, _form: Option<&str>, req: &Request) {
        use rapidr_ui_app::desktop::{FileRequest, HostCmd};
        let freq = FileRequest {
            save: req.save,
            multi: req.multi,
            title: req.title.clone(),
            filters: req.filters.iter()
                .map(|f| (f.name.clone(), f.patterns.clone()))
                .collect(),
            filter_index: req.filter_index,
            dir: req.dir.clone(),
            file_name: req.file_name.clone(),
            folder: req.folder,
        };
        crate::with_kern(|k| {
            k.desk.cmds.push(HostCmd::FileDialog { id, form: None, req: freq });
        });
    }

    fn files_answer(self, id: u64) -> Option<Vec<String>> {
        crate::with_kern(|k| k.host.file_dialog(id)).flatten()
    }

    fn capture_and_end(self, prefix: &str) {
        let shots = crate::with_kern(|k| {
            crate::sync_desk(k);
            let order = k.desk.stacking();
            let mut shots = Vec::new();
            for f in &order {
                if let Some((px, _report)) =
                    rapidr_ui_host_winit::capture_checked(&mut k.desk, &SeplStore, f)
                {
                    let title = k.desk.forms.get(f)
                        .map(|w| w.spec.title.clone()).unwrap_or_default();
                    shots.push((title, px));
                }
            }
            shots
        });
        if let Some(shots) = shots {
            for (n, (title, px)) in shots.into_iter().enumerate() {
                let path = format!("{prefix}-{}.bmp", n + 1);
                match std::fs::write(&path,
                    rapidr_value::objects::codec::encode_bmp(&px))
                {
                    Ok(()) => eprintln!("[rapidr] captured window '{title}' to {path}"),
                    Err(e) => eprintln!("[rapidr] can't write {path}: {e}"),
                }
            }
        }
        std::process::exit(0);
    }

    fn script_input(self, input: ScriptInput) {
        use rapidr_ui_app::desktop::script_input;
        match input {
            rapidr_ui_app::windows::ScriptInput::Hold(ms) => {
                crate::with_kern(|k| {
                    k.host.hold(std::time::Duration::from_millis(ms.max(0) as u64));
                });
            }
            input => {
                crate::with_kern(|k| {
                    script_input(self, &mut k.desk, &SeplStore, input);
                });
            }
        }
    }

}
