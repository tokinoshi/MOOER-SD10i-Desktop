// The connection to the amp over Bluetooth Low Energy: service FFF0, written on FFF3 (with a response), answering on
// FFF2. Writes go one at a time, in the order they are asked for. Knob moves are sent at most every SEND_EVERY per
// module, the latest one winning, and what the amp sends back for a module just set is not passed on (it would snap a
// knob back while it is dragged).
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use btleplug::api::{Central, CentralEvent, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use uuid::{uuid, Uuid};

use crate::protocol::catalog::ModuleId;
use crate::protocol::codec::{command, parse_module, parse_preset, parse_version, ModuleState, Preset, Tone};
use crate::protocol::frame::{frame, Deframer};

const SERVICE: Uuid = uuid!("0000fff0-0000-1000-8000-00805f9b34fb");
const WRITE: Uuid = uuid!("0000fff3-0000-1000-8000-00805f9b34fb");
const NOTIFY: Uuid = uuid!("0000fff2-0000-1000-8000-00805f9b34fb");
/// The amp's name starts with this.
const NAME: &str = "SD10i";
/// How long to look for the amp before giving up.
const LOOK_FOR: Duration = Duration::from_secs(15);
const SEND_EVERY: Duration = Duration::from_millis(50);
const ECHO_FOR: Duration = Duration::from_millis(400);
const ANSWER_WITHIN: Duration = Duration::from_millis(3000);

pub enum AmpEvent {
    /// A module was changed on the amp.
    Module(ModuleId, Vec<u16>),
    /// The amp says what it plays now (after switching presets on it).
    Current(Preset),
    /// The connection is gone (not by disconnecting).
    Disconnected,
}

#[derive(Debug)]
pub enum AmpError {
    NoBluetooth,
    Failed,
    /// Something gone wrong that the user is not told about: no amp found, a preset this app cannot read.
    Quiet,
}

impl AmpError {
    /// What to tell the user, if anything.
    pub fn message(&self) -> Option<&'static str> {
        match self {
            AmpError::NoBluetooth => Some("当前设备缺少蓝牙服务"),
            AmpError::Failed => Some("蓝牙连接失败"),
            AmpError::Quiet => None,
        }
    }
}

type Result<T> = std::result::Result<T, AmpError>;

/// A frame to write, and where to say whether it was written.
type Write = (Vec<u8>, Option<oneshot::Sender<bool>>);

struct Waiter {
    matches: Box<dyn Fn(&[u8]) -> bool + Send>,
    answer: oneshot::Sender<Vec<u8>>,
}

#[derive(Default)]
struct State {
    waiters: Vec<Waiter>,
    /// The latest move of each module not sent yet.
    pending: HashMap<ModuleId, ModuleState>,
    /// The modules sent less than SEND_EVERY ago.
    resting: HashSet<ModuleId>,
    sent_at: HashMap<ModuleId, Instant>,
    closed: bool,
    tasks: Vec<JoinHandle<()>>,
}

struct Inner {
    peripheral: Peripheral,
    writes: mpsc::UnboundedSender<Write>,
    events: mpsc::UnboundedSender<AmpEvent>,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct AmpLink(Arc<Inner>);

impl PartialEq for AmpLink {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl AmpLink {
    /// Finds the amp (the first device named SD10i…) and connects. What the amp does by itself comes on the receiver.
    pub async fn connect() -> Result<(AmpLink, mpsc::UnboundedReceiver<AmpEvent>)> {
        let manager = Manager::new().await.map_err(|_| AmpError::NoBluetooth)?;
        let adapter = manager.adapters().await.ok().and_then(|list| list.into_iter().next()).ok_or(AmpError::NoBluetooth)?;
        let peripheral = find(&adapter).await?;
        peripheral.connect().await.map_err(|_| AmpError::Failed)?;
        match Self::start(&adapter, peripheral.clone()).await {
            Ok(link) => Ok(link),
            Err(error) => {
                let _ = peripheral.disconnect().await;
                Err(error)
            }
        }
    }

    async fn start(adapter: &Adapter, peripheral: Peripheral) -> Result<(AmpLink, mpsc::UnboundedReceiver<AmpEvent>)> {
        peripheral.discover_services().await.map_err(|_| AmpError::Failed)?;
        let characteristic = |id: Uuid| peripheral.characteristics().into_iter().find(|item| item.service_uuid == SERVICE && item.uuid == id);
        let (Some(writer), Some(reader)) = (characteristic(WRITE), characteristic(NOTIFY)) else {
            return Err(AmpError::Failed);
        };
        let mut notifications = peripheral.notifications().await.map_err(|_| AmpError::Failed)?;
        let mut adapter_events = adapter.events().await.map_err(|_| AmpError::Failed)?;
        peripheral.subscribe(&reader).await.map_err(|_| AmpError::Failed)?;

        let (writes, to_write) = mpsc::unbounded_channel::<Write>();
        let (events, received) = mpsc::unbounded_channel();
        let link = AmpLink(Arc::new(Inner { peripheral: peripheral.clone(), writes, events, state: Mutex::default() }));

        let writing = tokio::spawn(write_all(peripheral.clone(), writer, to_write));
        let reader_link = link.weak();
        let reading = tokio::spawn(async move {
            let mut deframer = Deframer::default();
            while let Some(note) = notifications.next().await {
                if note.uuid != NOTIFY {
                    continue;
                }
                let Some(link) = reader_link.upgrade().map(AmpLink) else { break };
                for payload in deframer.push(&note.value) {
                    link.receive(&payload);
                }
            }
        });
        let id = peripheral.id();
        let watcher_link = link.weak();
        let watching = tokio::spawn(async move {
            while let Some(event) = adapter_events.next().await {
                if matches!(&event, CentralEvent::DeviceDisconnected(gone) if *gone == id) {
                    if let Some(link) = watcher_link.upgrade().map(AmpLink) {
                        link.close(true);
                    }
                    break;
                }
            }
        });
        link.state().tasks = vec![writing, reading, watching];
        Ok((link, received))
    }

    fn weak(&self) -> Weak<Inner> {
        Arc::downgrade(&self.0)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The amp's name and versions.
    pub async fn version(&self) -> Result<String> {
        let answer = self.request(command::version(), |payload| payload.first() == Some(&0x01)).await?;
        Ok(parse_version(&answer).unwrap_or_else(|| "SD10i".into()))
    }

    /// What the amp plays now, with the number of the preset it comes from.
    pub async fn read_current(&self) -> Result<Preset> {
        let answer = self.request(command::read_current(), |payload| payload.first() == Some(&0xa1)).await?;
        parse_preset(&answer).ok_or(AmpError::Quiet)
    }

    pub async fn read_preset(&self, slot: usize) -> Result<Preset> {
        let answer = self.request(command::read_preset(slot), move |payload| payload.len() > 1 && payload[0] == 0x97 && usize::from(payload[1]) == slot).await?;
        parse_preset(&answer).ok_or(AmpError::Quiet)
    }

    /// Switches the amp to a preset and reads what it plays then.
    pub async fn switch_preset(&self, slot: usize) -> Result<Preset> {
        self.send(command::switch_preset(slot)).await?;
        self.read_current().await
    }

    /// Sets a module of what the amp plays now (not saved). Quick changes are thinned out.
    pub fn set_module(&self, id: ModuleId, state: ModuleState) {
        let now = {
            let mut shared = self.state();
            shared.pending.insert(id, state);
            !shared.resting.contains(&id)
        };
        if now {
            self.flush(id);
        }
    }

    pub async fn set_order(&self, order: &[ModuleId]) -> Result<()> {
        self.send(command::order(order)).await
    }

    /// Makes the amp play a whole tone (not saved).
    pub async fn send_tone(&self, tone: &Tone) -> Result<()> {
        for id in ModuleId::ALL {
            {
                let mut shared = self.state();
                shared.pending.remove(&id);
                shared.sent_at.insert(id, Instant::now());
            }
            self.send(command::module(id, tone.module(id))).await?;
        }
        self.set_order(&tone.order).await
    }

    /// Saves what the amp plays now into a preset, and reads the preset back.
    pub async fn save(&self, slot: usize, name: &str) -> Result<Preset> {
        // The knob moves still waiting go first.
        let waiting: Vec<_> = {
            let mut shared = self.state();
            let waiting: Vec<_> = shared.pending.drain().collect();
            for (id, _) in &waiting {
                shared.sent_at.insert(*id, Instant::now());
            }
            waiting
        };
        for (id, state) in waiting {
            self.enqueue(command::module(id, &state), None);
        }
        self.send(command::save(slot, name)).await?;
        self.read_preset(slot).await
    }

    pub fn disconnect(&self) {
        self.close(false);
    }

    /// Sends a module's latest move, then rests for SEND_EVERY before sending the next.
    fn flush(&self, id: ModuleId) {
        let state = {
            let mut shared = self.state();
            match shared.pending.remove(&id).filter(|_| !shared.closed) {
                Some(state) => {
                    shared.resting.insert(id);
                    shared.sent_at.insert(id, Instant::now());
                    state
                }
                None => {
                    shared.resting.remove(&id);
                    return;
                }
            }
        };
        self.enqueue(command::module(id, &state), None);
        let link = self.weak();
        tokio::spawn(async move {
            tokio::time::sleep(SEND_EVERY).await;
            if let Some(link) = link.upgrade() {
                AmpLink(link).flush(id);
            }
        });
    }

    fn enqueue(&self, payload: Vec<u8>, done: Option<oneshot::Sender<bool>>) -> bool {
        let Some(framed) = frame(&payload) else { return false };
        !self.state().closed && self.0.writes.send((framed, done)).is_ok()
    }

    async fn send(&self, payload: Vec<u8>) -> Result<()> {
        let (done, written) = oneshot::channel();
        if !self.enqueue(payload, Some(done)) {
            return Err(AmpError::Failed);
        }
        match written.await {
            Ok(true) => Ok(()),
            _ => Err(AmpError::Failed),
        }
    }

    async fn request(&self, payload: Vec<u8>, matches: impl Fn(&[u8]) -> bool + Send + 'static) -> Result<Vec<u8>> {
        let (answer, answered) = oneshot::channel();
        self.state().waiters.push(Waiter { matches: Box::new(matches), answer });
        let asked = async {
            self.send(payload).await?;
            answered.await.map_err(|_| AmpError::Failed)
        };
        let result = tokio::time::timeout(ANSWER_WITHIN, asked).await.unwrap_or(Err(AmpError::Failed));
        // A waiter not answered is dropped (its answer can no longer be sent).
        self.state().waiters.retain(|waiter| !waiter.answer.is_closed());
        result
    }

    fn receive(&self, payload: &[u8]) {
        let mut shared = self.state();
        shared.waiters.retain(|waiter| !waiter.answer.is_closed());
        if let Some(at) = shared.waiters.iter().position(|waiter| (waiter.matches)(payload)) {
            let waiter = shared.waiters.remove(at);
            let _ = waiter.answer.send(payload.to_vec());
            if payload.first() == Some(&0xa1) {
                return;
            }
        } else if payload.first() == Some(&0xa1) {
            if let Some(preset) = parse_preset(payload) {
                let _ = self.0.events.send(AmpEvent::Current(preset));
            }
            return;
        }
        if let Some((id, numbers)) = parse_module(payload) {
            let echo = shared.sent_at.get(&id).is_some_and(|at| at.elapsed() <= ECHO_FOR);
            if !echo && !shared.pending.contains_key(&id) {
                let _ = self.0.events.send(AmpEvent::Module(id, numbers));
            }
        }
    }

    fn close(&self, lost: bool) {
        let tasks = {
            let mut shared = self.state();
            if shared.closed {
                return;
            }
            shared.closed = true;
            shared.pending.clear();
            shared.waiters.clear();
            std::mem::take(&mut shared.tasks)
        };
        if lost {
            let _ = self.0.events.send(AmpEvent::Disconnected);
        }
        let peripheral = self.0.peripheral.clone();
        tokio::spawn(async move {
            for task in &tasks {
                task.abort();
            }
            let _ = peripheral.disconnect().await;
        });
    }
}

/// Writes the frames one at a time, as they come.
async fn write_all(peripheral: Peripheral, writer: Characteristic, mut frames: mpsc::UnboundedReceiver<Write>) {
    while let Some((framed, done)) = frames.recv().await {
        let written = peripheral.write(&writer, &framed, WriteType::WithResponse).await.is_ok();
        if let Some(done) = done {
            let _ = done.send(written);
        }
    }
}

/// Looks for a device named like the amp, the first one found.
async fn find(adapter: &Adapter) -> Result<Peripheral> {
    adapter.start_scan(ScanFilter::default()).await.map_err(|_| AmpError::NoBluetooth)?;
    let found = tokio::time::timeout(LOOK_FOR, async {
        loop {
            for peripheral in adapter.peripherals().await.unwrap_or_default() {
                let named = peripheral.properties().await.ok().flatten().and_then(|props| props.local_name);
                if named.is_some_and(|name| name.starts_with(NAME)) {
                    return peripheral;
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await;
    let _ = adapter.stop_scan().await;
    found.map_err(|_| AmpError::Quiet)
}
