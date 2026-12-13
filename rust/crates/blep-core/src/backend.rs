use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use btleplug::api::{
    Central, CentralEvent, CentralState, Manager as _, Peripheral as _, ScanFilter,
};
use futures::StreamExt;
use tokio::task::JoinHandle;

use crate::error::{BleError, Result};
use crate::events::{Event, EventSink};
use crate::peripheral::Peripheral;
use crate::types::parse_uuid;

/// Entry point. Owns the platform manager (one per process is enough).
pub struct Backend {
    manager: btleplug::platform::Manager,
    sink: EventSink,
}

impl Backend {
    pub async fn new(sink: EventSink) -> Result<Self> {
        let manager = btleplug::platform::Manager::new()
            .await
            .map_err(BleError::from)?;
        Ok(Self { manager, sink })
    }

    pub async fn adapters(&self) -> Result<Vec<Arc<Adapter>>> {
        let adapters = self
            .manager
            .adapters()
            .await
            .map_err(BleError::from)?;
        Ok(adapters
            .into_iter()
            .map(|central| Adapter::new(central, self.sink.clone()))
            .collect())
    }
}

struct Shared {
    id: u64,
    sink: EventSink,
    peripherals: Mutex<HashMap<String, Arc<Peripheral>>>,
    seen: Mutex<HashSet<String>>,
}

pub struct Adapter {
    central: btleplug::platform::Adapter,
    shared: Arc<Shared>,
    scanning: AtomicBool,
    scan_task: Mutex<Option<JoinHandle<()>>>,
}

impl Adapter {
    fn new(central: btleplug::platform::Adapter, sink: EventSink) -> Arc<Self> {
        Arc::new(Self {
            central,
            shared: Arc::new(Shared {
                id: crate::peripheral::next_id(),
                sink,
                peripherals: Mutex::new(HashMap::new()),
                seen: Mutex::new(HashSet::new()),
            }),
            scanning: AtomicBool::new(false),
            scan_task: Mutex::new(None),
        })
    }

    pub fn id(&self) -> u64 {
        self.shared.id
    }

    pub async fn info(&self) -> Result<String> {
        self.central.adapter_info().await.map_err(Into::into)
    }

    pub async fn address(&self) -> Result<String> {
        Ok(self
            .central
            .adapter_address()
            .await
            .ok()
            .flatten()
            .map(|address| address.to_string())
            .unwrap_or_default())
    }

    pub async fn is_powered_on(&self) -> Result<bool> {
        Ok(matches!(
            self.central.adapter_state().await?,
            CentralState::PoweredOn
        ))
    }

    pub fn is_scanning(&self) -> bool {
        self.scanning.load(Ordering::SeqCst)
    }

    /// Starts scanning. `services` accepts short or full UUIDs; empty means
    /// no filter. Clients must be able to handle devices outside the filter.
    pub async fn start_scan(&self, services: Vec<String>) -> Result<()> {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return Ok(());
        }

        let filter = ScanFilter {
            services: services
                .iter()
                .map(|uuid| parse_uuid(uuid))
                .collect::<Result<Vec<_>>>()?,
        };

        if let Err(error) = self.central.start_scan(filter).await {
            self.scanning.store(false, Ordering::SeqCst);
            return Err(error.into());
        }

        let mut events = self.central.events().await?;
        let central = self.central.clone();
        let shared = self.shared.clone();

        let handle = tokio::spawn(async move {
            while let Some(event) = events.next().await {
                match event {
                    CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id) => {
                        if let Ok(peripheral) = central.peripheral(&id).await {
                            shared.upsert(peripheral).await;
                        }
                    }
                    CentralEvent::DeviceConnected(id) => {
                        if let Ok(peripheral) = central.peripheral(&id).await {
                            shared.update_connection(&peripheral, true);
                        }
                    }
                    CentralEvent::DeviceDisconnected(id) => {
                        if let Ok(peripheral) = central.peripheral(&id).await {
                            shared.update_connection(&peripheral, false);
                        }
                    }
                    CentralEvent::RssiUpdate { id, .. } => {
                        if let Ok(peripheral) = central.peripheral(&id).await {
                            if let Some(wrapper) = shared.lookup(&peripheral.id().to_string()) {
                                let _ = (shared.sink)(Event::DeviceUpdated {
                                    device: wrapper.id(),
                                });
                            }
                        }
                    }
                    CentralEvent::StateUpdate(state) => {
                        let _ = (shared.sink)(Event::AdapterStateChanged {
                            adapter: shared.id,
                            powered: matches!(state, CentralState::PoweredOn),
                        });
                    }
                    _ => {}
                }
            }
        });

        *self.scan_task.lock().unwrap() = Some(handle);
        let _ = (self.shared.sink)(Event::ScanStarted {
            adapter: self.shared.id,
        });
        Ok(())
    }

    pub async fn stop_scan(&self) -> Result<()> {
        if !self.scanning.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        if let Some(handle) = self.scan_task.lock().unwrap().take() {
            handle.abort();
        }
        self.central.stop_scan().await?;
        let _ = (self.shared.sink)(Event::ScanStopped {
            adapter: self.shared.id,
        });
        Ok(())
    }

    /// Devices discovered so far, in discovery order is not guaranteed;
    /// sort by address for a stable listing.
    pub async fn devices(&self) -> Result<Vec<Arc<Peripheral>>> {
        for peripheral in self.central.peripherals().await? {
            self.shared.upsert(peripheral).await;
        }
        let mut devices: Vec<Arc<Peripheral>> = self
            .shared
            .peripherals
            .lock()
            .unwrap()
            .values()
            .cloned()
            .collect();
        devices.sort_by(|a, b| {
            a.address()
                .cmp(&b.address())
                .then_with(|| a.key().cmp(&b.key()))
        });
        Ok(devices)
    }

    pub fn device_by_address(&self, address: &str) -> Option<Arc<Peripheral>> {
        self.shared.lookup(address)
    }

    /// Finds a known device by core id (used to resolve scan events).
    pub async fn device_by_id(&self, id: u64) -> Option<Arc<Peripheral>> {
        if let Some(found) = self
            .shared
            .peripherals
            .lock()
            .unwrap()
            .values()
            .find(|device| device.id() == id)
            .cloned()
        {
            return Some(found);
        }
        let _ = self.devices().await;
        self.shared
            .peripherals
            .lock()
            .unwrap()
            .values()
            .find(|device| device.id() == id)
            .cloned()
    }

    /// Blocks until a device with the given name/advertised name appears or
    /// the timeout elapses. Names are matched case-insensitively as a
    /// prefix, so `"ESP"` finds `"ESP32-Sensor"`.
    pub async fn find_device_by_name(&self, name: &str, timeout: Duration) -> Result<Arc<Peripheral>> {
        let deadline = tokio::time::Instant::now() + timeout;
        let needle = name.to_lowercase();
        loop {
            for device in self.devices().await? {
                if let Ok(device_name) = device.name().await {
                    if !device_name.is_empty()
                        && device_name.to_lowercase().starts_with(&needle)
                    {
                        return Ok(device);
                    }
                }
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(BleError::not_found(format!(
                    "no device whose name starts with '{name}' within {timeout:?}"
                )));
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// Scans for `duration`, then stops. Returns everything seen.
    pub async fn scan_for(&self, duration: Duration) -> Result<Vec<Arc<Peripheral>>> {
        self.start_scan(Vec::new()).await?;
        tokio::time::sleep(duration).await;
        self.stop_scan().await?;
        self.devices().await
    }
}

impl Shared {
    fn lookup(&self, key_or_address: &str) -> Option<Arc<Peripheral>> {
        let map = self.peripherals.lock().unwrap();
        if let Some(found) = map.get(key_or_address) {
            return Some(found.clone());
        }
        map.values()
            .find(|device| {
                device.address().eq_ignore_ascii_case(key_or_address)
                    || device.key().eq_ignore_ascii_case(key_or_address)
            })
            .cloned()
    }

    async fn upsert(&self, peripheral: btleplug::platform::Peripheral) {
        let address = peripheral.id().to_string();
        let (wrapper, is_new) = {
            let mut map = self.peripherals.lock().unwrap();
            match map.get(&address) {
                Some(existing) => {
                    existing.refresh_inner(peripheral);
                    (existing.clone(), false)
                }
                None => {
                    let created = Peripheral::new(self.id, peripheral, self.sink.clone());
                    map.insert(address.clone(), created.clone());
                    (created, true)
                }
            }
        };
        {
            let mut seen = self.seen.lock().unwrap();
            if is_new {
                seen.insert(address);
            }
        }
        let event = if is_new {
            Event::DeviceFound {
                adapter: self.id,
                device: wrapper.id(),
            }
        } else {
            Event::DeviceUpdated {
                device: wrapper.id(),
            }
        };
        let _ = (self.sink)(event);
    }

    fn update_connection(&self, peripheral: &btleplug::platform::Peripheral, connected: bool) {
        if let Some(wrapper) = self.lookup(&peripheral.id().to_string()) {
            wrapper.set_connected(connected);
            let event = if connected {
                Event::DeviceConnected {
                    device: wrapper.id(),
                }
            } else {
                Event::DeviceDisconnected {
                    device: wrapper.id(),
                }
            };
            let _ = (self.sink)(event);
        }
    }
}
