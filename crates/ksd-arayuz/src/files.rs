//! Files dropped on the window. winit tells of them under X11 only, so under
//! Wayland the window listens itself, on a queue of its own.

use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::ComponentHandle;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use wayland_client::backend::Backend;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child};

use crate::MainWindow;
use crate::ui::task::Task;

const LIST: &str = "text/uri-list";
/// More than the longest path takes.
const LONGEST: u64 = 64 * 1024;
/// How long the other program may take to name the file.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq)]
pub enum Let {
    File(PathBuf),
    /// Something was let go, but no local file was named.
    Unnamed,
}

#[derive(Default)]
pub struct Dropped {
    over: bool,
    file: Option<Let>,
    looked: bool,
    wayland: Option<Wayland>,
}

/// Starts to listen; what comes is taken with [`Dropped::poll`].
pub fn listen(window: &MainWindow, dropped: &Rc<RefCell<Dropped>>) {
    let d = dropped.clone();
    window.window().on_winit_window_event(move |_, event| {
        if let Ok(mut d) = d.try_borrow_mut() {
            match event {
                WindowEvent::HoveredFile(_) => d.over = true,
                WindowEvent::HoveredFileCancelled => d.over = false,
                WindowEvent::DroppedFile(path) => {
                    d.over = false;
                    d.file = Some(Let::File(path.clone()));
                }
                WindowEvent::Focused(_) => {
                    if let Some(w) = &mut d.wayland {
                        w.renew();
                    }
                }
                _ => {}
            }
        }
        EventResult::Propagate
    });
}

impl Dropped {
    /// Whether a file is held over the window, and what was let go.
    pub fn poll(&mut self, window: &MainWindow) -> (bool, Option<Let>) {
        if !self.looked && window.window().has_winit_window() {
            self.looked = true;
            self.wayland = Wayland::of(window);
        }
        if let Some(w) = &mut self.wayland {
            let heard = w.queue.dispatch_pending(&mut w.drag).is_ok();
            self.file = w.drag.named();
            self.over = w.drag.over;
            if !heard || w.queue.flush().is_err() {
                self.wayland = None;
                self.over = false;
            }
        }
        (self.over, self.file.take())
    }

    /// Has to happen before the connection of the window is closed.
    pub fn close(&mut self) {
        self.wayland = None;
    }
}

struct Wayland {
    drag: Drag,
    queue: EventQueue<Drag>,
}

#[derive(Default)]
struct Drag {
    manager: Option<WlDataDeviceManager>,
    seat: Option<WlSeat>,
    device: Option<WlDataDevice>,
    /// Named, but not yet known to be a drag or the clipboard.
    offer: Option<(WlDataOffer, bool)>,
    /// What is held over the window, if it is a file.
    held: Option<WlDataOffer>,
    /// The other side agreed to a copy.
    agreed: bool,
    over: bool,
    reading: Option<Reading>,
}

/// A file that was let go and whose name is on its way.
struct Reading {
    name: Option<Task<Option<PathBuf>>>,
    since: Instant,
    offer: WlDataOffer,
    agreed: bool,
}

impl Reading {
    /// Only now may the other side forget the file.
    fn finish(self) {
        // Without an agreed action this would be an error that ends the
        // connection of the whole window.
        if self.agreed && self.offer.version() >= 3 {
            self.offer.finish();
        }
        self.offer.destroy();
    }
}

impl Wayland {
    fn of(window: &MainWindow) -> Option<Self> {
        let display = window.window().with_winit_window(|w| {
            let handle = w.display_handle().ok()?;
            match handle.as_raw() {
                RawDisplayHandle::Wayland(d) => Some(d.display),
                _ => None,
            }
        })??;
        // SAFETY: the display belongs to the window, which is alive here, and
        // `close` drops everything made from it before the window goes.
        let backend = unsafe { Backend::from_foreign_display(display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        queue.flush().ok()?;
        Some(Self {
            drag: Drag::default(),
            queue,
        })
    }
}

impl Wayland {
    /// The clipboard has a device of its own on the same connection, and GNOME
    /// offers a drag to one of the two only: the newest, until the focus moves.
    fn renew(&mut self) {
        let d = &mut self.drag;
        if d.held.is_some() {
            return;
        }
        if let (Some(m), Some(s)) = (&d.manager, &d.seat) {
            let new = m.get_data_device(s, &self.queue.handle(), ());
            if let Some(old) = d.device.replace(new).filter(|o| o.version() >= 2) {
                old.release();
            }
            let _ = self.queue.flush();
        }
    }
}

impl Drag {
    fn let_go(&mut self) {
        if let Some(o) = self.held.take() {
            o.destroy();
        }
        self.over = false;
        self.agreed = false;
    }

    fn receive(&mut self) {
        let Some(offer) = self.held.take() else {
            return;
        };
        self.over = false;
        let name = pipe().map(|(read, write)| {
            offer.receive(LIST.into(), write.as_fd());
            // The file name comes from another program, which may be slow.
            Task::run(move || {
                let mut text = Vec::new();
                File::from(read).take(LONGEST).read_to_end(&mut text).ok()?;
                first_file(&String::from_utf8_lossy(&text))
            })
        });
        let new = Reading {
            name,
            since: Instant::now(),
            offer,
            agreed: std::mem::take(&mut self.agreed),
        };
        if let Some(old) = self.reading.replace(new) {
            old.finish();
        }
    }

    fn named(&mut self) -> Option<Let> {
        let r = self.reading.as_mut()?;
        let file = Task::take(&mut r.name).flatten();
        if file.is_none() && r.name.is_some() && r.since.elapsed() < PATIENCE {
            return None;
        }
        self.reading.take()?.finish();
        Some(file.map_or(Let::Unnamed, Let::File))
    }
}

fn pipe() -> Option<(OwnedFd, OwnedFd)> {
    let mut ends = [0; 2];
    // SAFETY: `ends` has room for the two numbers the call writes.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return None;
    }
    // SAFETY: both were just opened here and belong to nobody else.
    unsafe { Some((OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1]))) }
}

/// The first local file of a list of addresses.
fn first_file(list: &str) -> Option<PathBuf> {
    let address = |l: &str| {
        let rest = l.trim().strip_prefix("file://")?;
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        path.starts_with('/').then(|| decoded(path))?
    };
    list.lines().find_map(address)
}

fn decoded(s: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut out = Vec::new();
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let mut digit = || char::from(bytes.next()?).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b => b,
        });
    }
    (!out.contains(&0)).then(|| std::ffi::OsString::from_vec(out).into())
}

impl Dispatch<WlRegistry, ()> for Drag {
    fn event(
        d: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        if interface == WlSeat::interface().name && d.seat.is_none() {
            d.seat = Some(registry.bind(name, 1, q, ()));
        } else if interface == WlDataDeviceManager::interface().name {
            d.manager = Some(registry.bind(name, version.min(3), q, ()));
        }
        if let (None, Some(m), Some(s)) = (&d.device, &d.manager, &d.seat) {
            d.device = Some(m.get_data_device(s, q, ()));
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Drag {
    fn event(
        d: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => d.offer = Some((id, false)),
            wl_data_device::Event::Enter { serial, id, .. } => {
                d.let_go();
                let known = d.offer.take();
                match (id, known) {
                    (Some(o), Some((k, true))) if o == k => {
                        o.accept(serial, Some(LIST.into()));
                        if o.version() >= 3 {
                            o.set_actions(DndAction::Copy, DndAction::Copy);
                        }
                        d.held = Some(o);
                        d.over = true;
                    }
                    (Some(o), _) => {
                        o.accept(serial, None);
                        o.destroy();
                    }
                    _ => {}
                }
            }
            wl_data_device::Event::Leave => d.let_go(),
            wl_data_device::Event::Drop => d.receive(),
            // The clipboard has a listener of its own.
            wl_data_device::Event::Selection { id } => {
                d.offer = None;
                if let Some(o) = id {
                    o.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(Drag, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataOffer, ()> for Drag {
    fn event(
        d: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type } if mime_type == LIST => {
                if let Some((_, files)) = d.offer.as_mut().filter(|(o, _)| o == offer) {
                    *files = true;
                }
            }
            wl_data_offer::Event::Action { dnd_action } => {
                d.agreed = dnd_action.into_result().is_ok_and(|a| a == DndAction::Copy);
            }
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(Drag: ignore WlDataDeviceManager);

impl Dispatch<WlSeat, ()> for Drag {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
