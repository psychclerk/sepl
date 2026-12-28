//! SEPL — standalone console runtime in Rust.
//!
//! Usage:
//!   sepl <script.se>          run a SEPL program (console language)
//!   sepl --http [port] [dir]  serve SEPL pages over plain HTTP (for trying)
//!   sepl --fcgi [port] [dir]  serve SEPL pages over FastCGI (for nginx/Apache)
//!   sepl --check <file.se>    read a page for mistakes without running it
//!   sepl new <name>           start a new SEPL app folder
//!   sepl --version            print the version

mod ast;
mod builtins;
mod hash;
mod interp;
mod interp_eval;
mod lexer;
mod parser;
mod parser_expr;
mod value;
mod web;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("SEPL console runtime (Rust)");
        eprintln!("Usage: sepl <script.se>");
        eprintln!("       sepl --http [port] [dir] [--host <addr>] [--quiet]");
        eprintln!("       sepl --fcgi [port] [dir] [--host <addr>] [--quiet]");
        eprintln!("       sepl --check <file.se>");
        eprintln!("       sepl new <name>");
        eprintln!("       sepl --version");
        return ExitCode::from(2);
    }
    if args[0] == "--version" {
        println!("sepl console runtime {} (Rust)", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args[0] == "new" {
        return scaffold(args.get(1).map(|s| s.as_str()));
    }
    if args[0] == "--check" {
        return check_file(args.get(1).map(|s| s.as_str()));
    }
    if args[0] == "--http" || args[0] == "--fcgi" {
        let fastcgi = args[0] == "--fcgi";
        let mut port = if fastcgi { 9000 } else { 8080 };
        let mut docroot: Option<PathBuf> = None;
        let mut host = String::from("127.0.0.1");
        let mut quiet = false;
        let mut positional = 0;
        for a in &args[1..] {
            if a == "--quiet" {
                quiet = true;
            } else if let Some(h) = a.strip_prefix("--host=") {
                host = h.to_string();
            } else if a == "--host" {
                // value taken from the next argument by the caller's layout;
                // handled below via positional counting
            } else {
                match positional {
                    0 => {
                        port = a.parse().unwrap_or(if fastcgi { 9000 } else { 8080 });
                    }
                    1 => docroot = Some(PathBuf::from(a)),
                    _ => {}
                }
                positional += 1;
            }
        }
        let docroot = docroot
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let result = if fastcgi {
            web::run_fcgi_on(&host, port, docroot, quiet)
        } else {
            web::run_http_on(&host, port, docroot, quiet)
        };
        if let Err(e) = result {
            eprintln!("SEPL cannot start the web server: {}", e);
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }
    let path = &args[0];
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("SEPL cannot find the file '{}'", path);
            return ExitCode::from(1);
        }
    };
    let stmts = match parser::parse_source(&src) {
        Ok(s) => s,
        Err(e) => {
            println!();
            println!("SEPL cannot read that line.");
            if e.line > 0 {
                println!("  In {} on line {}", path, e.line);
            }
            println!("  {}", e.msg);
            if !e.correction.is_empty() {
                println!("  Did you mean: {}?", e.correction);
            }
            return ExitCode::from(1);
        }
    };
    let script_dir = PathBuf::from(path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut interp = interp::Interp::new(script_dir);
    match interp.run(&stmts) {
        Ok(()) => match interp.exit_code {
            Some(c) if c != 0 => ExitCode::from(c as u8),
            _ => ExitCode::SUCCESS,
        },
        Err(e) => {
            println!();
            println!("SEPL error.");
            if e.line > 0 {
                println!("  In {} on line {}", path, e.line);
            }
            println!("  {}", e.msg);
            if !e.correction.is_empty() {
                println!("  Did you mean: {}?", e.correction);
            }
            ExitCode::from(1)
        }
    }
}

/// sepl --check <file.se>: read a page for mistakes without running it.
fn check_file(path: Option<&str>) -> ExitCode {
    let path = match path {
        Some(p) => p,
        None => {
            eprintln!("Which file should SEPL check? Try: sepl --check pages/index.se");
            return ExitCode::from(2);
        }
    };
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("SEPL cannot find the file '{}'", path);
            return ExitCode::from(1);
        }
    };
    match parser::parse_source(&src) {
        Ok(_) => {
            println!("{} looks good.", path);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("SEPL cannot read that line.");
            if e.line > 0 {
                eprintln!("  In {} on line {}", path, e.line);
            }
            eprintln!("  {}", e.msg);
            if !e.correction.is_empty() {
                eprintln!("  Did you mean: {}?", e.correction);
            }
            ExitCode::from(1)
        }
    }
}

/// sepl new <name>: start a small, well-formed app folder.
fn scaffold(name: Option<&str>) -> ExitCode {
    let name = match name {
        Some(n) if !n.is_empty() => n,
        _ => {
            eprintln!("Name the app: sepl new myapp");
            return ExitCode::from(2);
        }
    };
    let ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok || name.starts_with('-') || name.starts_with('.') {
        eprintln!("'{}' is not a good folder name", name);
        return ExitCode::from(2);
    }
    let root = PathBuf::from(name);
    if root.exists() {
        eprintln!("The folder '{}' already exists", name);
        return ExitCode::from(1);
    }
    let write = |rel: &str, content: &str| -> std::io::Result<()> {
        let p = root.join(rel);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(p, content)
    };
    if let Err(e) = (|| -> std::io::Result<()> {
        write(
            "pages/layout.se",
            "# layout.se — the frame every page renders inside.\n\
             # Put the shared top here, then 'put the page content', then the bottom.\n\n\
             put the page \"header.se\"\n\
             put the page content\n\
             put the page \"footer.se\"\n",
        )?;
        write(
            "pages/header.se",
            "# header.se — shared top of every page.\n\n\
             put a link to \"/\" saying \"Home\"\n\
             put a heading saying \"\" with level 6\n",
        )?;
        write(
            "pages/footer.se",
            "# footer.se — shared bottom of every page.\n\n\
             put a paragraph saying \"Made with SEPL.\"\n",
        )?;
        write(
            "pages/index.se",
            "# index.se — the home page.\n\n\
             set the page title to \"Home\"\n\
             set the layout to \"layout.se\"\n\n\
             put a heading saying \"Welcome\" with level 1\n\
             put a paragraph saying \"This app runs with: sepl --http 8080 pages\"\n",
        )?;
        write(
            "pages/error.se",
            "# error.se — shown when a page fails (the status is already set).\n\n\
             set the page title to \"Something went wrong\"\n\
             set the layout to \"layout.se\"\n\n\
             put a heading saying \"Something went wrong\" with level 1\n\
             put a paragraph saying the error message\n\
             put a link to \"/\" saying \"Back to the home page\"\n",
        )?;
        write(
            "README.md",
            format!(
                "# {}\n\n\
                 A SEPL app. Run it:\n\n\
                 ```\n\
                 sepl --http 8080 pages\n\
                 ```\n\n\
                 Pages live in `pages/`; `layout.se` is the shared frame.\n\
                 Check a page for mistakes: `sepl --check pages/index.se`\n",
                name
            )
            .as_str(),
        )?;
        Ok(())
    })() {
        eprintln!("SEPL could not create the app: {}", e);
        return ExitCode::from(1);
    }
    println!("Created {}/", name);
    println!("  pages/index.se   the home page");
    println!("  pages/layout.se  the shared frame");
    println!("  pages/error.se   the error page");
    println!("Run it:  sepl --http 8080 {}/pages", name);
    ExitCode::SUCCESS
}
