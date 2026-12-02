//! `doctopus view`: a document's conversion in the browser.
//!
//! The document is converted as `doctopus convert` converts it, but kept in
//! memory, and the web app of the `doctopus-web` crate shows it from a web
//! server on 127.0.0.1 (see [`doctopus_web::serve`]). The page shows the
//! new conversion when the file changes, and the command runs until it is
//! stopped.

use std::fmt::Write as _;
use std::io;
use std::process::{Command, Stdio};
use std::thread;

use doctopus_core::Address;
use doctopus_core::render::RenderOptions;
use doctopus_web::Conversion;
use doctopus_web::serve::Server;

use crate::cli::{ViewArgs, stem};
use crate::failure::{Code, Failure};
use crate::load::{engine, load};
use crate::output::{note, print};

/// `doctopus view`.
pub(crate) fn run(args: &ViewArgs, max_depth: u32) -> Result<(), Failure> {
    let address = Address::parse(&args.address);
    let source = address.to_string();
    let watched = address.file.clone();
    let convert = {
        let (source, name, formulas) = (source.clone(), stem(&address), args.formulas);
        move || -> Result<Conversion, Failure> {
            let engine = engine(max_depth, formulas);
            let (document, _) = load(&engine, &address)?.into_document(&address)?;
            let mut options = RenderOptions::new(address.clone());
            options.formulas = formulas;
            Ok(Conversion::from_document(
                &document, &source, &name, &options,
            ))
        }
    };
    // A file that cannot be read fails here, as with the other commands.
    let first = convert()?;
    let server = Server::bind(args.port).map_err(|err| {
        Failure::new(
            Code::Failed,
            format!("cannot serve on 127.0.0.1:{}: {err}", args.port),
        )
        .hint("pick another port with --port, or leave it out to take any free one")
    })?;
    let url = server.url();
    let mut out = String::new();
    let _ = writeln!(out, "source: {source}");
    let _ = writeln!(out, "url: {url}");
    let _ = writeln!(
        out,
        "note: the page shows the new conversion when the file changes; this command runs until stopped (Ctrl-C)"
    );
    print(&out)?;
    if !args.no_open
        && let Err(err) = open(&url)
    {
        note(&format!(
            "could not open a browser ({err}); open the url above in one"
        ));
    }
    server
        .serve(
            watched,
            first,
            Box::new(move || convert().map_err(|failure| failure.message)),
        )
        .map_err(|err| Failure::new(Code::Failed, format!("stopped serving: {err}")))
}

/// Open `url` in the default browser, without waiting for it.
fn open(url: &str) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // `start` takes the first quoted argument as a window title.
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    } else {
        Command::new("xdg-open")
    };
    let mut child = command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    thread::spawn(move || child.wait());
    Ok(())
}
