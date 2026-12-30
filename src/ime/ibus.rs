//! Direct IBus input contexts over the user's local D-Bus socket.
//! Activate with the Cargo feature `ibus` and IME backend `ibus`.
use super::*;
use crate::{Vec2, state::Wake, vec2};
use async_io::{Timer, block_on};
use futures_lite::{StreamExt, future};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use zbus::{
    Message, Proxy, connection,
    proxy::{Builder, CacheProperties},
    zvariant::{OwnedObjectPath, Value},
};

const BUS: &str = "org.freedesktop.IBus";
const CTX: &str = "org.freedesktop.IBus.InputContext";
const SERVICE: &str = "org.freedesktop.IBus.Service";
const CAPS: u32 = 1 | 4 | 8 | 32;

fn text_variant(text: &str) -> Value<'_> {
    let dict = HashMap::<&str, Value<'_>>::new;
    let attrs = Value::new(("IBusAttrList", dict(), Vec::<Value<'_>>::new()));
    Value::new(("IBusText", dict(), text, attrs))
}

fn unbox<'a>(value: &'a Value<'a>) -> &'a Value<'a> {
    let mut v = value;
    while let Value::Value(inner) = v {
        v = inner.as_ref();
    }
    v
}
fn read_text(v: &Value<'_>) -> Option<String> {
    match unbox(v) {
        Value::Str(text) => Some(text.to_string()),
        Value::Structure(text) => {
            let fields = text.fields();
            if !matches!(fields.first(),Some(Value::Str(name)) if name.as_str()=="IBusText") {
                return None;
            }
            read_text(fields.get(2)?)
        }
        _ => None,
    }
}
fn candidates(v: &Value<'_>, visible: bool) -> Option<CandidateList> {
    let Value::Structure(table) = unbox(v) else {
        return None;
    };
    let f = table.fields();
    let [
        Value::Str(name),
        _,
        Value::U32(size),
        Value::U32(cursor),
        _,
        _,
        _,
        Value::Array(items),
        ..,
    ] = f
    else {
        return None;
    };
    if name.as_str() != "IBusLookupTable" {
        return None;
    }
    let labels = match f.get(8) {
        Some(Value::Array(v)) => v.inner(),
        _ => &[],
    };
    let entries = items
        .inner()
        .iter()
        .take(4096)
        .enumerate()
        .map(|(i, v)| Candidate {
            text: read_text(v).unwrap_or_default(),
            label: labels.get(i).and_then(read_text).unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    Some(CandidateList {
        entries,
        visible,
        page_size: *size as usize,
        cursor: *cursor as usize,
    })
}

#[derive(Default)]
struct ContextState {
    preedit: String,
    caret: usize,
    table: CandidateList,
}
impl ContextState {
    fn signal(&mut self, m: &Message) -> Option<Input> {
        let header = m.header();
        let body = m.body();
        let member = header.member()?.as_str();
        match member {
            "CommitText" => {
                let value = body.deserialize::<Value<'_>>().ok()?;
                *self = Self::default();
                Some(Input::Commit(read_text(&value)?))
            }
            "UpdatePreeditText" | "UpdatePreeditTextWithMode" => {
                let (text, offset, show) = if member == "UpdatePreeditText" {
                    body.deserialize::<(Value<'_>, u32, bool)>().ok()?
                } else {
                    let (v, at, b, _) = body.deserialize::<(Value<'_>, u32, bool, u32)>().ok()?;
                    (v, at, b)
                };
                self.preedit = read_text(&text)?;
                self.caret = self
                    .preedit
                    .char_indices()
                    .nth(offset as usize)
                    .map_or(self.preedit.len(), |(n, _)| n);
                Some(self.composition(show))
            }
            "ShowPreeditText" | "HidePreeditText" => {
                Some(self.composition(member == "ShowPreeditText"))
            }
            "DeleteSurroundingText" => {
                let (at, count) = body.deserialize::<(i32, u32)>().ok()?;
                Some(Input::DeleteSurrounding(at, count))
            }
            "UpdateLookupTable" => {
                let (v, show) = body.deserialize::<(Value<'_>, bool)>().ok()?;
                self.table = candidates(&v, show)?;
                Some(Input::Candidates(self.table.clone()))
            }
            "ShowLookupTable" | "HideLookupTable" => {
                self.table.visible = member == "ShowLookupTable";
                Some(Input::Candidates(self.table.clone()))
            }
            _ => None,
        }
    }
    fn composition(&self, show: bool) -> Input {
        if show {
            Input::Preedit(self.preedit.clone(), Some((self.caret, self.caret)))
        } else {
            Input::Preedit(String::new(), None)
        }
    }
}
fn keysym(k: &Key) -> Option<u32> {
    use xkeysym::key as x;
    Some(match k {
        Key::Char(s) => xkeysym::Keysym::from_char(s.chars().next()?).raw(),
        Key::Enter => x::Return,
        Key::Tab => x::Tab,
        Key::Space => x::space,
        Key::Escape => x::Escape,
        Key::Backspace => x::BackSpace,
        Key::Delete => x::Delete,
        Key::Insert => x::Insert,
        Key::Home => x::Home,
        Key::End => x::End,
        Key::PageUp => x::Page_Up,
        Key::PageDown => x::Page_Down,
        Key::Left => x::Left,
        Key::Right => x::Right,
        Key::Up => x::Up,
        Key::Down => x::Down,
        Key::F(n @ 1..=35) => x::F1 + u32::from(*n) - 1,
        _ => return None,
    })
}

type Event = (u64, Input);
/// A single IBus input context. The signal listener is canceled on drop.
/// Focus generations discard late commits when moving between text fields.
pub struct IBus {
    context: Proxy<'static>,
    service: Proxy<'static>,
    epoch: Arc<AtomicU64>,
    wake: Arc<Mutex<Option<Wake>>>,
    events: mpsc::Receiver<Event>,
    stop: async_channel::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
    last_rect: Option<[i32; 4]>,
    last_text: Option<(String, Selection)>,
    origin: Vec2,
    scale: f32,
}
impl IBus {
    /// Discover the daemon socket without running external programs.
    pub fn address(config: &IbusConfig) -> Option<String> {
        if !config.address.is_empty() {
            return Some(config.address.clone());
        }
        if let Ok(address) = env::var("IBUS_ADDRESS")
            && !address.is_empty()
        {
            return Some(address);
        }
        let root = env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| Path::new(&p).join(".config")))?;
        let display = env::var("WAYLAND_DISPLAY").ok().or_else(|| {
            env::var("DISPLAY").ok().map(|s| {
                s.rsplit(':')
                    .next()
                    .unwrap_or_default()
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
        })?;
        if display.is_empty() {
            return None;
        }
        for file in fs::read_dir(root.join("ibus/bus")).ok()?.flatten() {
            if !file
                .file_name()
                .to_string_lossy()
                .ends_with(&format!("-{display}"))
            {
                continue;
            }
            if let Ok(contents) = fs::read_to_string(file.path())
                && let Some(address) = contents
                    .lines()
                    .find_map(|s| s.strip_prefix("IBUS_ADDRESS="))
            {
                return Some(address.trim().to_owned());
            }
        }
        None
    }
    pub fn connect(config: &IbusConfig) -> Result<Self> {
        let address = Self::address(config).context("IBus address is unavailable")?;
        ensure!(
            address.starts_with("unix:") && !address.contains(';'),
            "expected a local IBus Unix socket"
        );
        let call = Duration::from_millis(u64::from(config.call_timeout_ms));
        let deadline = Duration::from_millis(u64::from(config.connect_timeout_ms));
        let setup = async {
            let conn = connection::Builder::address(address.as_str())?
                .method_timeout(call)
                .build()
                .await?;
            let proxy = |path: String, interface: &'static str| -> zbus::Result<_> {
                Ok(Builder::<Proxy>::new(&conn)
                    .destination(config.service_name.clone())?
                    .path(path)?
                    .interface(interface)?
                    .cache_properties(CacheProperties::No)
                    .build())
            };
            let bus = proxy(config.object_path.clone(), BUS)?.await?;
            let path: OwnedObjectPath = bus.call("CreateInputContext", &config.client_name).await?;
            let service = proxy(path.to_string(), SERVICE)?.await?;
            let context = proxy(path.to_string(), CTX)?.await?;
            let mut signals = context.receive_all_signals().await?;
            let _: () = context.call("SetCapabilities", &CAPS).await?;
            let epoch = Arc::new(AtomicU64::new(0));
            let wake = Arc::new(Mutex::new(None::<Wake>));
            let (tx, events) = mpsc::sync_channel::<Event>(1024);
            let (stop, rx) = async_channel::bounded(1);
            let current = epoch.clone();
            let listener = wake.clone();
            let worker = thread::Builder::new()
                .name("scraps_ui-ibus".into())
                .spawn(move || {
                    let mut state = ContextState::default();
                    let mut prev = 0;
                    block_on(async {
                        loop {
                            let Some(m) = future::or(
                                async {
                                    let _ = rx.recv().await;
                                    None
                                },
                                signals.next(),
                            )
                            .await
                            else {
                                break;
                            };
                            let id = current.load(Ordering::Acquire);
                            if id & 1 == 0 {
                                continue;
                            }
                            if prev != id {
                                prev = id;
                                state = ContextState::default();
                            }
                            if let Some(input) = state.signal(&m)
                                && tx.try_send((id, input)).is_ok()
                            {
                                let wake = listener.lock().unwrap().clone();
                                if let Some(w) = wake {
                                    w();
                                }
                            }
                        }
                    });
                })?;
            Ok(Self {
                context,
                service,
                epoch,
                wake,
                events,
                stop,
                worker: Some(worker),
                last_rect: None,
                last_text: None,
                origin: vec2(0., 0.),
                scale: 1.,
            })
        };
        block_on(future::or(setup, async {
            Timer::after(deadline).await;
            anyhow::bail!("IBus connection timed out")
        }))
    }
    fn focused(&self) -> bool {
        self.epoch.load(Ordering::Acquire) & 1 != 0
    }
    /// Send an XKB keysym and optional hardware code. Returns whether IBus consumed it.
    pub fn process(&self, keyval: u32, keycode: u32, mods: Modifiers, down: bool) -> bool {
        if !self.focused() {
            return false;
        }
        let state = u32::from(mods.shift)
            | (u32::from(mods.ctrl) << 2)
            | (u32::from(mods.alt) << 3)
            | (u32::from(mods.meta) << 26)
            | (u32::from(!down) << 30);
        block_on(
            self.context
                .call("ProcessKeyEvent", &(keyval, keycode, state)),
        )
        .unwrap_or(false)
    }
}
impl ImeBackend for IBus {
    fn focus(&mut self, focused: bool) {
        if self.focused() == focused {
            return;
        }
        self.epoch.fetch_add(1, Ordering::Release);
        self.last_rect = None;
        self.last_text = None;
        if !focused {
            let _ = block_on(self.context.call_noreply("Reset", &()));
        }
        let _ = block_on(
            self.context
                .call_noreply(if focused { "FocusIn" } else { "FocusOut" }, &()),
        );
    }
    fn set_window(&mut self, origin: Vec2, scale: f32) {
        self.origin = origin;
        self.scale = scale;
    }
    fn update(&mut self, r: Rect, text: &str, sel: Selection) {
        if !self.focused() {
            return;
        }
        let pos = self.origin + r.origin() * self.scale;
        let rect = [
            pos.x.round() as i32,
            pos.y.round() as i32,
            (r.w * self.scale).ceil() as i32,
            (r.h * self.scale).ceil() as i32,
        ];
        if self.last_rect != Some(rect) {
            let [x, y, w, h] = rect;
            let _ = block_on(
                self.context
                    .call_noreply("SetCursorLocation", &(x, y, w.max(1), h.max(1))),
            );
            self.last_rect = Some(rect);
        }
        if self
            .last_text
            .as_ref()
            .is_none_or(|(s, r)| s != text || *r != sel)
            && !text.contains('\0')
        {
            let chars = |i: usize| {
                text[..text.floor_char_boundary(i.min(text.len()))]
                    .chars()
                    .count() as u32
            };
            let body = (text_variant(text), chars(sel.caret), chars(sel.anchor));
            let _ = block_on(self.context.call_noreply("SetSurroundingText", &body));
            self.last_text = Some((text.to_owned(), sel));
        }
    }
    fn process_key(&mut self, key: &Key, down: bool, mods: Modifiers, _: bool) -> bool {
        keysym(key).is_some_and(|v| self.process(v, 0, mods, down))
    }
    fn poll(&mut self) -> Option<Input> {
        while let Ok((id, input)) = self.events.try_recv() {
            if self.epoch.load(Ordering::Acquire) == id {
                return Some(input);
            }
        }
        None
    }
    fn set_waker(&mut self, wake: Wake) {
        *self.wake.lock().unwrap() = Some(wake);
    }
}
impl Drop for IBus {
    fn drop(&mut self) {
        self.focus(false);
        let _ = self.stop.try_send(());
        let _ = block_on(self.service.call_noreply("Destroy", &()));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
    };
    use zbus::{interface, object_server::SignalEmitter};
    struct Daemon(Child);
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[derive(Default)]
    struct Bus;
    #[interface(name = "org.freedesktop.IBus")]
    impl Bus {
        fn create_input_context(&self, client: &str) -> OwnedObjectPath {
            assert_eq!(client, "scrapsUI");
            OwnedObjectPath::try_from("/org/freedesktop/IBus/InputContext_1").unwrap()
        }
    }
    #[derive(Default, Debug)]
    struct Calls {
        caps: u32,
        focus: bool,
        text: Option<(String, u32, u32)>,
        cursor: Option<[i32; 4]>,
        destroyed: bool,
    }
    #[derive(Clone)]
    struct Context(Arc<Mutex<Calls>>);
    #[interface(name = "org.freedesktop.IBus.InputContext")]
    impl Context {
        fn set_capabilities(&self, caps: u32) {
            self.0.lock().unwrap().caps = caps;
        }
        fn focus_in(&self) {
            self.0.lock().unwrap().focus = true;
        }
        fn focus_out(&self) {
            self.0.lock().unwrap().focus = false;
        }
        fn reset(&self) {}
        fn set_cursor_location(&self, x: i32, y: i32, w: i32, h: i32) {
            self.0.lock().unwrap().cursor = Some([x, y, w, h]);
        }
        fn set_surrounding_text(&self, value: Value<'_>, caret: u32, anchor: u32) {
            assert_eq!(value.value_signature().to_string(), "(sa{sv}sv)");
            self.0.lock().unwrap().text = Some((read_text(&value).unwrap(), caret, anchor));
        }
        async fn process_key_event(
            &self,
            value: u32,
            _code: u32,
            _flags: u32,
            #[zbus(signal_emitter)] out: SignalEmitter<'_>,
        ) -> zbus::fdo::Result<bool> {
            if value == u32::from('a') {
                out.emit(
                    CTX,
                    "UpdatePreeditText",
                    &(text_variant("日🌿"), 1_u32, true),
                )
                .await?;
                let table = Value::new((
                    "IBusLookupTable",
                    HashMap::<&str, Value<'_>>::new(),
                    2_u32,
                    1_u32,
                    true,
                    false,
                    0_i32,
                    vec![text_variant("日"), text_variant("にち")],
                    vec![text_variant("1"), text_variant("2")],
                ));
                out.emit(CTX, "UpdateLookupTable", &(table, true)).await?;
                Ok(true)
            } else if value == xkeysym::key::Return {
                out.emit(CTX, "CommitText", &text_variant("日本")).await?;
                Ok(true)
            } else if value == xkeysym::key::BackSpace {
                out.emit(CTX, "DeleteSurroundingText", &(-1_i32, 1_u32))
                    .await?;
                Ok(true)
            } else {
                Ok(false)
            }
        }
    }
    struct Service(Arc<Mutex<Calls>>);
    #[interface(name = "org.freedesktop.IBus.Service")]
    impl Service {
        fn destroy(&self) {
            self.0.lock().unwrap().destroyed = true;
        }
    }

    #[test]
    #[ignore = "starts a private dbus-daemon"]
    fn private_bus_roundtrip() -> Result<()> {
        let socket = tempfile::Builder::new()
            .prefix("scraps_ui-dbus")
            .tempdir_in("/tmp")?;
        let mut daemon = Daemon(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1", "--nopidfile"])
                .arg(format!(
                    "--address=unix:path={}/bus",
                    socket.path().display()
                ))
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let mut address = String::new();
        BufReader::new(daemon.0.stdout.take().unwrap()).read_line(&mut address)?;
        let cfg = IbusConfig {
            address: address.trim().into(),
            connect_timeout_ms: 3000,
            call_timeout_ms: 1500,
            ..Default::default()
        };
        let calls = Arc::new(Mutex::new(Calls::default()));
        let path = "/org/freedesktop/IBus/InputContext_1";
        let _server = block_on(
            connection::Builder::address(cfg.address.as_str())?
                .name(BUS)?
                .serve_at(cfg.object_path.as_str(), Bus)?
                .serve_at(path, Context(calls.clone()))?
                .serve_at(path, Service(calls.clone()))?
                .build(),
        )?;
        let mut input = IBus::connect(&cfg)?;
        let (tx, rx) = mpsc::channel();
        input.set_waker(Arc::new(move || {
            let _ = tx.send(());
        }));
        input.focus(true);
        input.set_window(vec2(40., 80.), 2.);
        input.update(
            Rect::new(8., 9., 1., 16.),
            "a🌿文",
            Selection {
                caret: 5,
                anchor: 8,
            },
        );
        let mods = Modifiers::default();
        assert!(!input.process_key(&Key::Home, true, mods, false));
        assert!(input.process_key(&Key::Char("a".into()), true, mods, false));
        let next = |input: &mut IBus| -> Result<Input> {
            rx.recv_timeout(Duration::from_secs(2))?;
            input.poll().ok_or_else(|| anyhow::anyhow!("missing event"))
        };
        assert_eq!(
            next(&mut input)?,
            Input::Preedit("日🌿".into(), Some((3, 3)))
        );
        let Input::Candidates(table) = next(&mut input)? else {
            anyhow::bail!("missing table");
        };
        assert_eq!(table.page(), 0..2);
        assert_eq!(table.cursor, 1);
        assert_eq!(
            table.entries[1],
            Candidate {
                text: "にち".into(),
                label: "2".into()
            }
        );
        assert!(input.process_key(&Key::Enter, true, mods, false));
        assert_eq!(next(&mut input)?, Input::Commit("日本".into()));
        assert!(input.process_key(&Key::Backspace, true, mods, false));
        assert_eq!(next(&mut input)?, Input::DeleteSurrounding(-1, 1));
        {
            let c = calls.lock().unwrap();
            assert_eq!(c.caps, CAPS);
            assert!(c.focus);
            assert_eq!(c.cursor, Some([56, 98, 2, 32]));
            assert_eq!(c.text, Some(("a🌿文".into(), 2, 3)));
        }
        input.focus(false);
        assert!(!input.process_key(&Key::Enter, true, mods, false));
        drop(input);
        let start = std::time::Instant::now();
        while !calls.lock().unwrap().destroyed {
            ensure!(start.elapsed().as_secs() < 2, "missing Destroy");
            thread::yield_now();
        }
        Ok(())
    }
}
