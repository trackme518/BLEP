use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use btleplug::api::{
    CharPropFlags, Characteristic, Peripheral as _, WriteType,
};
use futures::StreamExt;
use tokio::task::JoinHandle;

use crate::error::{BleError, Result};
use crate::events::{Event, EventSink};
use crate::types::{
    parse_uuid, uuid_to_string, CharacteristicInfo, DescriptorInfo, ServiceInfo,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

pub struct Peripheral {
    id: u64,
    adapter_id: u64,
    inner: Mutex<btleplug::platform::Peripheral>,
    sink: EventSink,
    connected: AtomicBool,
    subscriptions: Mutex<HashSet<String>>,
    notify_task: Mutex<Option<JoinHandle<()>>>,
    notify_running: Arc<AtomicBool>,
}

impl Peripheral {
    pub(crate) fn new(
        adapter_id: u64,
        inner: btleplug::platform::Peripheral,
        sink: EventSink,
    ) -> Arc<Self> {
        Arc::new(Self {
            id: next_id(),
            adapter_id,
            inner: Mutex::new(inner),
            sink,
            connected: AtomicBool::new(false),
            subscriptions: Mutex::new(HashSet::new()),
            notify_task: Mutex::new(None),
            notify_running: Arc::new(AtomicBool::new(false)),
        })
    }

    // Keep the BLEP/JNI handle stable, but follow the platform's current peripheral.
    // CoreBluetooth rediscovery creates a new notification channel for the same UUID.
    pub(crate) fn refresh_inner(&self, peripheral: btleplug::platform::Peripheral) {
        *self.inner.lock().unwrap() = peripheral;
    }

    // Clone the platform handle so no lock is held across an await.
    fn inner(&self) -> btleplug::platform::Peripheral {
        self.inner.lock().unwrap().clone()
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn adapter_id(&self) -> u64 {
        self.adapter_id
    }

    /// Human-facing address. CoreBluetooth never reveals real addresses, so
    /// macOS reports all zeros: fall back to the platform id there.
    pub fn address(&self) -> String {
        let address = self.inner().address().to_string();
        if address.is_empty() || address.replace(':', "").chars().all(|c| c == '0') {
            self.inner().id().to_string()
        } else {
            address
        }
    }

    /// Stable per-platform identity (a UUID on macOS, a MAC-address-like
    /// string on Windows/Linux). Always unique per device, unlike `address`
    /// which CoreBluetooth reports as all zeros.
    pub fn key(&self) -> String {
        self.inner().id().to_string()
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn mtu(&self) -> u16 {
        self.inner().mtu()
    }

    pub(crate) fn set_connected(&self, connected: bool) {
        self.connected.store(connected, Ordering::SeqCst);
    }

    async fn properties(&self) -> Result<btleplug::api::PeripheralProperties> {
        self.inner()
            .properties()
            .await
            .map_err(BleError::from)?
            .ok_or_else(|| BleError::not_found("device has no properties yet (not scanned)"))
    }

    pub async fn name(&self) -> Result<String> {
        let properties = self.properties().await?;
        Ok(properties
            .local_name
            .or(properties.advertisement_name)
            .unwrap_or_default())
    }

    pub async fn rssi(&self) -> Result<i16> {
        if self.connected() {
            if let Ok(rssi) = self.inner().read_rssi().await {
                return Ok(rssi);
            }
        }
        Ok(self.properties().await?.rssi.unwrap_or(-127))
    }

    pub async fn tx_power(&self) -> Result<i16> {
        Ok(self.properties().await?.tx_power_level.unwrap_or(-127))
    }

    pub async fn manufacturer_data(&self) -> Result<Vec<(u16, Vec<u8>)>> {
        let mut data: Vec<(u16, Vec<u8>)> = self
            .properties()
            .await?
            .manufacturer_data
            .into_iter()
            .collect();
        data.sort_by_key(|(id, _)| *id);
        Ok(data)
    }

    pub async fn connect(&self, timeout: Option<Duration>) -> Result<()> {
        let timeout = timeout.unwrap_or(Duration::from_secs(15));
        let inner = self.inner();
        inner
            .connect_with_timeout(timeout)
            .await
            .map_err(BleError::from)?;
        self.connected.store(true, Ordering::SeqCst);
        if let Err(error) = inner.discover_services_with_timeout(timeout).await {
            self.connected.store(false, Ordering::SeqCst);
            let _ = inner.disconnect().await;
            return Err(error.into());
        }
        // A remote disconnect may leave a task listening on the previous channel.
        self.stop_notification_task();
        self.start_notification_task().await?;
        let _ = (self.sink)(Event::DeviceConnected { device: self.id });
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.stop_notification_task();
        self.inner().disconnect().await?;
        self.connected.store(false, Ordering::SeqCst);
        let _ = (self.sink)(Event::DeviceDisconnected { device: self.id });
        Ok(())
    }

    pub async fn is_connected(&self) -> bool {
        self.inner().is_connected().await.unwrap_or(false)
    }

    pub async fn discover_services(&self) -> Result<()> {
        self.inner().discover_services().await?;
        Ok(())
    }

    pub fn services(&self) -> Vec<ServiceInfo> {
        self.inner()
            .services()
            .iter()
            .map(|service| ServiceInfo {
                uuid: uuid_to_string(service.uuid),
                primary: service.primary,
                characteristics: service
                    .characteristics
                    .iter()
                    .map(characteristic_info)
                    .collect(),
            })
            .collect()
    }

    pub fn characteristics(&self) -> Vec<CharacteristicInfo> {
        self.inner()
            .characteristics()
            .iter()
            .map(characteristic_info)
            .collect()
    }

    pub fn find_characteristic(
        &self,
        service_uuid: &str,
        characteristic_uuid: &str,
    ) -> Result<Characteristic> {
        let service_uuid = parse_uuid(service_uuid)?;
        let characteristic_uuid = parse_uuid(characteristic_uuid)?;
        self.inner()
            .characteristics()
            .into_iter()
            .find(|c| c.uuid == characteristic_uuid && c.service_uuid == service_uuid)
            .ok_or_else(|| {
                BleError::not_found(format!(
                    "characteristic {characteristic_uuid} not found in service {service_uuid}"
                ))
            })
    }

    pub async fn read(&self, service_uuid: &str, characteristic_uuid: &str) -> Result<Vec<u8>> {
        self.require_connected()?;
        let characteristic = self.find_characteristic(service_uuid, characteristic_uuid)?;
        self.inner().read(&characteristic).await.map_err(Into::into)
    }

    pub async fn write(
        &self,
        service_uuid: &str,
        characteristic_uuid: &str,
        data: &[u8],
        with_response: bool,
    ) -> Result<()> {
        self.require_connected()?;
        let characteristic = self.find_characteristic(service_uuid, characteristic_uuid)?;
        if with_response && !characteristic.properties.contains(CharPropFlags::WRITE) {
            return Err(BleError::not_supported(
                "characteristic does not support write-with-response",
            ));
        }
        if !with_response
            && !characteristic
                .properties
                .contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
        {
            return Err(BleError::not_supported(
                "characteristic does not support write-without-response",
            ));
        }
        let write_type = if with_response {
            WriteType::WithResponse
        } else {
            WriteType::WithoutResponse
        };
        self.inner()
            .write(&characteristic, data, write_type)
            .await
            .map_err(Into::into)
    }

    pub async fn subscribe(&self, service_uuid: &str, characteristic_uuid: &str) -> Result<()> {
        self.require_connected()?;
        let characteristic = self.find_characteristic(service_uuid, characteristic_uuid)?;
        if !characteristic.properties.contains(CharPropFlags::NOTIFY)
            && !characteristic.properties.contains(CharPropFlags::INDICATE)
        {
            return Err(BleError::not_supported(
                "characteristic does not support notify or indicate",
            ));
        }
        self.start_notification_task().await?;
        self.inner().subscribe(&characteristic).await?;
        self.subscriptions
            .lock()
            .unwrap()
            .insert(subscription_key(&characteristic));
        Ok(())
    }

    pub async fn unsubscribe(&self, service_uuid: &str, characteristic_uuid: &str) -> Result<()> {
        let characteristic = self.find_characteristic(service_uuid, characteristic_uuid)?;
        let _ = self.inner().unsubscribe(&characteristic).await;
        self.subscriptions
            .lock()
            .unwrap()
            .remove(&subscription_key(&characteristic));
        Ok(())
    }

    pub async fn read_descriptor(
        &self,
        service_uuid: &str,
        characteristic_uuid: &str,
        descriptor_uuid: &str,
    ) -> Result<Vec<u8>> {
        self.require_connected()?;
        let descriptor = self.find_descriptor(service_uuid, characteristic_uuid, descriptor_uuid)?;
        self.inner().read_descriptor(&descriptor).await.map_err(Into::into)
    }

    pub async fn write_descriptor(
        &self,
        service_uuid: &str,
        characteristic_uuid: &str,
        descriptor_uuid: &str,
        data: &[u8],
    ) -> Result<()> {
        self.require_connected()?;
        let descriptor = self.find_descriptor(service_uuid, characteristic_uuid, descriptor_uuid)?;
        self.inner()
            .write_descriptor(&descriptor, data)
            .await
            .map_err(Into::into)
    }

    fn find_descriptor(
        &self,
        service_uuid: &str,
        characteristic_uuid: &str,
        descriptor_uuid: &str,
    ) -> Result<btleplug::api::Descriptor> {
        let descriptor_uuid = parse_uuid(descriptor_uuid)?;
        let characteristic = self.find_characteristic(service_uuid, characteristic_uuid)?;
        characteristic
            .descriptors
            .into_iter()
            .find(|descriptor| descriptor.uuid == descriptor_uuid)
            .ok_or_else(|| {
                BleError::not_found(format!("descriptor {descriptor_uuid} not found"))
            })
    }

    fn require_connected(&self) -> Result<()> {
        if self.connected() {
            Ok(())
        } else {
            Err(BleError::not_connected("device is not connected"))
        }
    }

    async fn start_notification_task(&self) -> Result<()> {
        if self.notify_task.lock().unwrap().is_some() {
            return Ok(());
        }
        let mut stream = self.inner().notifications().await?;
        let sink = self.sink.clone();
        let device = self.id;
        let running = self.notify_running.clone();
        running.store(true, Ordering::SeqCst);

        let handle = tokio::spawn(async move {
            while let Some(notification) = stream.next().await {
                if !running.load(Ordering::SeqCst) {
                    break;
                }
                let _ = sink(Event::Value {
                    device,
                    service: uuid_to_string(notification.service_uuid),
                    characteristic: uuid_to_string(notification.uuid),
                    data: notification.value,
                });
            }
        });
        *self.notify_task.lock().unwrap() = Some(handle);
        Ok(())
    }

    fn stop_notification_task(&self) {
        self.notify_running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.notify_task.lock().unwrap().take() {
            handle.abort();
        }
    }
}

impl Drop for Peripheral {
    fn drop(&mut self) {
        self.notify_running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.notify_task.lock().unwrap().take() {
            handle.abort();
        }
    }
}

fn subscription_key(characteristic: &Characteristic) -> String {
    format!(
        "{}/{}",
        uuid_to_string(characteristic.service_uuid),
        uuid_to_string(characteristic.uuid)
    )
}

fn characteristic_info(characteristic: &Characteristic) -> CharacteristicInfo {
    CharacteristicInfo {
        uuid: uuid_to_string(characteristic.uuid),
        service_uuid: uuid_to_string(characteristic.service_uuid),
        properties: characteristic.properties.bits(),
        descriptors: characteristic
            .descriptors
            .iter()
            .map(|descriptor| DescriptorInfo {
                uuid: uuid_to_string(descriptor.uuid),
            })
            .collect(),
    }
}

