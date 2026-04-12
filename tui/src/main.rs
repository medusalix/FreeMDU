mod bar;
mod popup;
mod session;
mod table;
mod worker;

use crate::{session::Session, worker::Response};
use anyhow::{Context, Result};
use clap::Parser;
use freemdu::serial::{self, NativePort};
use futures::{StreamExt, future::FutureExt};
use ratatui::{
    DefaultTerminal,
    buffer::Buffer,
    crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyModifiers},
    layout::{Constraint, Flex, Layout, Margin, Position, Rect},
    style::Stylize,
    text::Line,
    widgets::{Block, BorderType, Borders, Padding, StatefulWidget, Widget},
};

#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    /// Serial port path (e.g. /dev/ttyACM0).
    serial_port: String,
    /// Maximum baud rate for device communication (e.g. 19200 baud).
    #[arg(short, long, value_name = "RATE", default_value = "2400")]
    max_baud_rate: u32,
}

#[derive(Default, Debug)]
struct App {
    session: Option<Session>,
    should_exit: bool,
}

impl App {
    async fn run(
        &mut self,
        port: NativePort,
        max_baud_rate: u32,
        term: &mut DefaultTerminal,
    ) -> Result<()> {
        let mut events = EventStream::new();
        let (mut rx, mut worker) = worker::spawn(port, max_baud_rate);

        while !self.should_exit {
            // Draw terminal widgets
            term.draw(|frame| {
                let mut cursor_pos = None;

                frame.render_stateful_widget(&*self, frame.area(), &mut cursor_pos);

                if let Some(pos) = cursor_pos {
                    frame.set_cursor_position(pos);
                }
            })?;

            // Handle terminal events and worker responses/errors
            tokio::select! {
                Some(evt) = events.next().fuse() => self
                    .handle_event(&evt?).context("Failed to handle event")?,
                Some(resp) = rx.recv() => self
                    .handle_worker_response(resp)
                    .context("Failed to handle worker response")?,
                res = &mut worker => res?.context("Failed to run worker")?,
            }
        }

        Ok(())
    }

    fn handle_event(&mut self, event: &Event) -> Result<()> {
        if let Some(sess) = &mut self.session
            && sess.handle_event(event)?
        {
            // Event was handled by session
            return Ok(());
        }

        if let Some(KeyEvent {
            code, modifiers, ..
        }) = event.as_key_press_event()
        {
            match code {
                KeyCode::Char('q') => self.should_exit = true,
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    self.should_exit = true;
                }
                _ => {}
            }
        }

        Ok(())
    }

    fn handle_worker_response(&mut self, resp: Response) -> Result<()> {
        match resp {
            Response::DeviceConnected {
                software_id,
                kind,
                actions,
                tx,
            } => {
                self.session = Some(Session::create(software_id, kind, actions, tx)?);
            }
            Response::DeviceDisconnected => self.session = None,
            _ => {
                if let Some(sess) = &mut self.session {
                    sess.handle_worker_response(resp)?;
                }
            }
        }

        Ok(())
    }
}

impl StatefulWidget for &App {
    type State = Option<Position>;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let area = area.inner(Margin::new(1, 0));
        let block = Block::bordered()
            .borders(Borders::TOP)
            .border_type(BorderType::Double)
            .padding(Padding::top(1))
            .title(
                Line::from(vec![
                    " ".into(),
                    "FreeMDU TUI ".into(),
                    env!("CARGO_PKG_VERSION").into(),
                    " ".into(),
                ])
                .bold()
                .centered(),
            );
        let inner = block.inner(area);

        if let Some(sess) = &self.session {
            // Session might set cursor position state
            sess.render(inner, buf, state);
        } else {
            let [center] = Layout::vertical([Constraint::Length(1)])
                .flex(Flex::Center)
                .areas(inner);

            "Waiting for device connection..."
                .bold()
                .into_centered_line()
                .render(center, buf);
        }

        block.render(area, buf);
    }
}

#[tokio::main(flavor = "local")]
async fn main() -> Result<()> {
    env_logger::init();

    let args = Args::parse();
    let port = serial::open(&args.serial_port).context("Failed to open serial port")?;
    let mut term = ratatui::init();
    let res = App::default()
        .run(port, args.max_baud_rate, &mut term)
        .await;

    ratatui::restore();

    res
}
