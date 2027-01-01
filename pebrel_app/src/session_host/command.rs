//! A second, read-only consumer. Never echo raw control strings to another
//! terminal or grant the observer PTY input/resize ownership.
use std::io::{self, Write};
use std::sync::atomic::Ordering;

use pebrel_terminal::Term;
use pebrel_terminal::event::{VoidListener, WindowSize};
use pebrel_terminal::grid::Dimensions;
use pebrel_terminal::index::{Column, Line, Point};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::TermMode;

use super::protocol::{Request, send};

#[derive(clap::Args, Debug)]
pub(crate) struct SessionCommand {
    #[command(subcommand)]
    action: Action,
}

#[derive(clap::Subcommand, Debug)]
enum Action {
    /// List surviving local pane IDs, even while the GUI is offline.
    List,
    /// Follow a live pane as JSON lines, without taking over the keyboard.
    Watch {
        pane: u64,
        #[arg(long)]
        once: bool,
    },
}

impl SessionCommand {
    pub(crate) fn run(self) -> io::Result<()> {
        let hosts = super::inventory()?;
        let mut out = io::stdout().lock();
        match self.action {
            Action::List => {
                writeln!(out, "{}", serde_json::to_string(&hosts.keys().collect::<Vec<_>>())?)
            },
            Action::Watch { pane, once } => {
                let (host, identity) = hosts.get(&pane).ok_or(io::ErrorKind::NotFound)?;
                let socket = host.connect()?;
                send(
                    &socket,
                    &Request::Attach {
                        id: pane,
                        identity: identity.clone(),
                        observe: true,
                        hooks: false,
                    },
                )?;
                let size =
                    WindowSize { num_cols: 80, num_lines: 24, cell_width: 8, cell_height: 16 };
                let term = FairMutex::new(Term::new(Default::default(), &size, VoidListener));
                let attachment = super::Attachment::default();
                super::client::mirror(
                    &socket,
                    &term,
                    &VoidListener,
                    &attachment,
                    None,
                    None,
                    true,
                    || Ok(()),
                    || {
                        let term = term.lock();
                        let cursor = term.grid().cursor.point;
                        let screen = term.bounds_to_string(
                            Point::new(Line(0), Column(0)),
                            Point::new(term.bottommost_line(), term.last_column()),
                        );
                        let frame = serde_json::json!({
                            "pane": pane, "pid": attachment.pid.load(Ordering::Acquire),
                            "cols": term.columns(), "rows": term.screen_lines(),
                            "cursor": [cursor.line.0, cursor.column.0],
                            "alternate": term.mode().contains(TermMode::ALT_SCREEN),
                            "history": term.history_size(), "screen": screen,
                        });
                        writeln!(out, "{frame}")?;
                        out.flush()?;
                        Ok(!once)
                    },
                )
            },
        }
    }
}
