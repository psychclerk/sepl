//! Event handling: handler registry, dispatch from the WndProc, and the
//! `cancel the close` / `the menu item text` plumbing.

use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

use sepl_ast::Stmt;
use sepl_vm::Interpreter;

use super::window::Win32Host;

thread_local! {
    pub static INTERP: RefCell<*const Interpreter> = const { RefCell::new(std::ptr::null()) };
    pub static CANCEL_CLOSE: Cell<bool> = const { Cell::new(false) };
    pub static CURRENT_MENU_TEXT: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn set_interp(interp: &Interpreter) {
    INTERP.with(|c| *c.borrow_mut() = interp as *const Interpreter);
}

pub fn with_interp<R>(f: impl FnOnce(&Interpreter) -> R) -> Option<R> {
    INTERP.with(|c| {
        let p = *c.borrow();
        if p.is_null() {
            None
        } else {
            Some(f(unsafe { &*p }))
        }
    })
}

pub fn request_cancel_close() {
    CANCEL_CLOSE.with(|c| c.set(true));
}

pub fn take_cancel_close() -> bool {
    CANCEL_CLOSE.with(|c| {
        let v = c.get();
        c.set(false);
        v
    })
}

pub fn set_current_menu_text(t: &str) {
    CURRENT_MENU_TEXT.with(|m| *m.borrow_mut() = t.to_string());
}

pub fn current_menu_text() -> String {
    CURRENT_MENU_TEXT.with(|m| m.borrow().clone())
}

/// Run an event body like a task: locals seeded from globals, writes to
/// existing global names go straight to globals, new names merge back.
pub fn run_handler(interp: &Interpreter, body: &[Stmt]) {
    let mut env = interp.globals.borrow().clone();
    interp.scope_depth.set(interp.scope_depth.get() + 1);
    let result = interp.run_block(body, &mut env);
    interp.scope_depth.set(interp.scope_depth.get() - 1);
    {
        let mut g = interp.globals.borrow_mut();
        for (k, v) in env.iter() {
            g.insert(k.clone(), v.clone());
        }
    }
    if let Err(e) = result {
        let report = interp.format_error(&e);
        (interp.stdout_fn)(&report);
        sepl_vm::errors::log_error(&report);
    }
}

/// Fire a named event on a widget/window by SEPL name.
pub fn dispatch(host: &Win32Host, name: &str, event: &str) {
    let body = {
        let st = host.state.borrow();
        st.control_handlers
            .get(&(name.to_ascii_lowercase(), event.to_string()))
            .cloned()
    };
    if let Some(body) = body {
        with_interp(|interp| run_handler(interp, &body));
    }
}

/// Fire a menu handler by command id; returns its label.
pub fn dispatch_menu(host: &Win32Host, id: u32) -> Option<String> {
    let body = {
        let st = host.state.borrow();
        st.menu_handlers.get(&id).map(|(label, b)| (label.clone(), b.clone()))
    };
    body.map(|(label, body)| {
        set_current_menu_text(&label);
        with_interp(|interp| run_handler(interp, &body));
        label
    })
}
