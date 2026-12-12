//! JNI bridge between the Rust core and the `blep` Java package.
//!
//! Java never receives Rust pointers: every object is registered by a stable
//! `u64` id and all calls go through that registry. Events are pushed to a
//! thread-safe queue and pulled by a single Java pump thread, which keeps the
//! callback path free of JVM-attach gymnastics.

use std::collections::{HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use blep_core::{Adapter, Backend, BleError, Event, EventSink, Peripheral};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString};
use jni::sys::{
    jboolean, jbyteArray, jint, jlong, jlongArray, jobjectArray, jstring, JNI_FALSE, JNI_TRUE,
};
use jni::JNIEnv;
use tokio::runtime::Runtime;

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();
static CTX: OnceLock<Mutex<Option<Arc<Ctx>>>> = OnceLock::new();

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .thread_name("blep-core")
            .build()
            .expect("failed to start BLEP runtime")
    })
}

struct Queue {
    items: Mutex<VecDeque<String>>,
    cv: Condvar,
}

impl Queue {
    fn new() -> Self {
        Self {
            items: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
        }
    }

    fn push(&self, line: String) {
        self.items.lock().unwrap().push_back(line);
        self.cv.notify_one();
    }

    fn pop(&self, timeout: Duration) -> Option<String> {
        let mut items = self.items.lock().unwrap();
        if items.is_empty() {
            let (next, _) = self.cv.wait_timeout(items, timeout).unwrap();
            items = next;
        }
        items.pop_front()
    }
}

fn queue() -> Arc<Queue> {
    QUEUE
        .get_or_init(|| Arc::new(Queue::new()))
        .clone()
}

struct Ctx {
    _backend: Backend,
    adapters: Vec<Arc<Adapter>>,
    peripherals: Mutex<HashMap<u64, Arc<Peripheral>>>,
}

impl Ctx {
    fn adapter(&self, id: u64) -> blep_core::Result<Arc<Adapter>> {
        self.adapters
            .iter()
            .find(|adapter| adapter.id() == id)
            .cloned()
            .ok_or_else(|| BleError::not_found(format!("unknown adapter handle {id}")))
    }

    fn register(&self, peripheral: Arc<Peripheral>) -> u64 {
        let id = peripheral.id();
        self.peripherals.lock().unwrap().insert(id, peripheral);
        id
    }

    fn device(&self, id: u64) -> blep_core::Result<Arc<Peripheral>> {
        self.peripherals
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or_else(|| BleError::not_found(format!("unknown device handle {id}")))
    }
}

fn ctx_slot() -> &'static Mutex<Option<Arc<Ctx>>> {
    CTX.get_or_init(|| Mutex::new(None))
}

fn ctx() -> Option<Arc<Ctx>> {
    ctx_slot().lock().unwrap().clone()
}

fn ensure_ctx() -> blep_core::Result<Arc<Ctx>> {
    if let Some(existing) = ctx() {
        return Ok(existing);
    }

    let mut slot = ctx_slot().lock().unwrap();
    if let Some(existing) = slot.as_ref() {
        return Ok(existing.clone());
    }

    let created = runtime().block_on(async {
        let events = queue();
        let sink: EventSink = Arc::new(move |event| events.push(encode_event(&event)));
        let backend = Backend::new(sink).await?;
        let adapters = backend.adapters().await?;
        Ok::<_, BleError>(Arc::new(Ctx {
            _backend: backend,
            adapters,
            peripherals: Mutex::new(HashMap::new()),
        }))
    })?;

    *slot = Some(created.clone());
    Ok(created)
}

fn encode_event(event: &Event) -> String {
    match event {
        Event::ScanStarted { adapter } => format!("scan_start\t{adapter}"),
        Event::ScanStopped { adapter } => format!("scan_stop\t{adapter}"),
        Event::DeviceFound { adapter, device } => format!("found\t{adapter}\t{device}"),
        Event::DeviceUpdated { device } => format!("updated\t{device}"),
        Event::DeviceConnected { device } => format!("connected\t{device}"),
        Event::DeviceDisconnected { device } => format!("disconnected\t{device}"),
        Event::Value {
            device,
            service,
            characteristic,
            data,
        } => format!(
            "value\t{device}\t{service}\t{characteristic}\t{}",
            hex_encode(data)
        ),
        Event::AdapterStateChanged { adapter, powered } => {
            format!("power\t{adapter}\t{}", if *powered { 1 } else { 0 })
        }
    }
}

fn hex_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 2);
    for byte in data {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

// ---------------------------------------------------------------------------
// JNI plumbing helpers
// ---------------------------------------------------------------------------

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "internal panic in BLEP".to_string()
    }
}

fn throw(env: &mut JNIEnv, error: &BleError) {
    let _ = env.throw_new(
        "blep/BlepException",
        format!("{}:{}", error.code as i32, error.message),
    );
}

/// Runs a fallible closure, converting errors and panics into a Java
/// `blep.BlepException` instead of unwinding across the FFI boundary.
fn run<T>(
    env: &mut JNIEnv,
    body: impl FnOnce(&mut JNIEnv) -> blep_core::Result<T>,
) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(|| body(env))) {
        Ok(Ok(value)) => Some(value),
        Ok(Err(error)) => {
            throw(env, &error);
            None
        }
        Err(payload) => {
            let message = panic_message(payload);
            let _ = env.throw_new("blep/BlepException", format!("0:{message}"));
            None
        }
    }
}

fn jstring_or_null(env: &mut JNIEnv, value: String) -> jstring {
    env.new_string(value)
        .map(|string| string.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn string_arg(env: &mut JNIEnv, value: &JString) -> blep_core::Result<String> {
    env.get_string(value)
        .map(|string| string.to_str().unwrap_or_default().to_string())
        .map_err(|error| BleError::invalid_argument(error.to_string()))
}

fn bytes_arg(env: &mut JNIEnv, value: &JByteArray) -> blep_core::Result<Vec<u8>> {
    env.convert_byte_array(value)
        .map_err(|error| BleError::invalid_argument(error.to_string()))
}

fn bytes_return(env: &mut JNIEnv, data: &[u8]) -> jbyteArray {
    env.byte_array_from_slice(data)
        .map(|array| array.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn strings_return(env: &mut JNIEnv, values: Vec<String>) -> jobjectArray {
    let Ok(array) = env.new_object_array(
        values.len() as i32,
        "java/lang/String",
        JObject::null(),
    ) else {
        return std::ptr::null_mut();
    };
    for (index, value) in values.into_iter().enumerate() {
        let Ok(string) = env.new_string(value) else {
            return std::ptr::null_mut();
        };
        if env
            .set_object_array_element(&array, index as i32, &string)
            .is_err()
        {
            return std::ptr::null_mut();
        }
    }
    array.into_raw()
}

fn strings_arg(env: &mut JNIEnv, array: &JObjectArray) -> blep_core::Result<Vec<String>> {
    let length = env
        .get_array_length(array)
        .map_err(|error| BleError::invalid_argument(error.to_string()))?;
    let mut values = Vec::with_capacity(length as usize);
    for index in 0..length {
        let element = env
            .get_object_array_element(array, index)
            .map_err(|error| BleError::invalid_argument(error.to_string()))?;
        let string = JString::from(element);
        values.push(string_arg(env, &string)?);
    }
    Ok(values)
}

fn longs_return(env: &mut JNIEnv, values: &[u64]) -> jlongArray {
    let values: Vec<jlong> = values.iter().map(|value| *value as jlong).collect();
    let Ok(array) = env.new_long_array(values.len() as i32) else {
        return std::ptr::null_mut();
    };
    if env.set_long_array_region(&array, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

macro_rules! null_on_error {
    ($env:expr, $body:expr) => {
        match run($env, $body) {
            Some(value) => value,
            None => return std::ptr::null_mut(),
        }
    };
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeInit(mut env: JNIEnv, _class: JClass) {
    run(&mut env, |_| ensure_ctx().map(|_| ()));
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeVersion(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    jstring_or_null(&mut env, env!("CARGO_PKG_VERSION").to_string())
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeShutdown(mut env: JNIEnv, _class: JClass) {
    run(&mut env, |_| {
        if let Some(context) = ctx() {
            for adapter in &context.adapters {
                let _ = runtime().block_on(adapter.stop_scan());
            }
        }
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// Adapters
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterCount(
    mut env: JNIEnv,
    _class: JClass,
) -> jint {
    match run(&mut env, |_| ensure_ctx().map(|context| context.adapters.len() as jint)) {
        Some(value) => value,
        None => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterHandle(
    mut env: JNIEnv,
    _class: JClass,
    index: jint,
) -> jlong {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        context
            .adapters
            .get(index as usize)
            .map(|adapter| adapter.id() as jlong)
            .ok_or_else(|| BleError::not_found(format!("no adapter at index {index}")))
    }) {
        Some(value) => value,
        None => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterInfo(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    let value = null_on_error!(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.adapter(handle as u64)?.info())
    });
    jstring_or_null(&mut env, value)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterAddress(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    let value = null_on_error!(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.adapter(handle as u64)?.address())
    });
    jstring_or_null(&mut env, value)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterPowered(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jboolean {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.adapter(handle as u64)?.is_powered_on())
    }) {
        Some(true) => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterStartScan(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    services: JObjectArray,
) {
    run(&mut env, |env| {
        let services = strings_arg(env, &services)?;
        let context = ensure_ctx()?;
        runtime().block_on(context.adapter(handle as u64)?.start_scan(services))
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterStopScan(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    run(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.adapter(handle as u64)?.stop_scan())
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterScanning(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jboolean {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        Ok(context.adapter(handle as u64)?.is_scanning())
    }) {
        Some(true) => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterDevices(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jlongArray {
    let ids = match run(&mut env, |_| {
        let context = ensure_ctx()?;
        let devices = runtime().block_on(context.adapter(handle as u64)?.devices())?;
        Ok(devices
            .into_iter()
            .map(|device| context.register(device))
            .collect::<Vec<u64>>())
    }) {
        Some(ids) => ids,
        None => return std::ptr::null_mut(),
    };
    longs_return(&mut env, &ids)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterDevice(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    device_id: jlong,
) -> jlong {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        let adapter = context.adapter(handle as u64)?;
        match runtime().block_on(adapter.device_by_id(device_id as u64)) {
            Some(device) => Ok(context.register(device) as jlong),
            None => Ok(-1),
        }
    }) {
        Some(value) => value,
        None => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterDeviceByAddress(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    address: JString,
) -> jlong {
    match run(&mut env, |env| {
        let address = string_arg(env, &address)?;
        let context = ensure_ctx()?;
        let adapter = context.adapter(handle as u64)?;
        match adapter.device_by_address(&address) {
            Some(device) => Ok(context.register(device) as jlong),
            None => Ok(-1),
        }
    }) {
        Some(value) => value,
        None => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeAdapterFindByName(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    name: JString,
    timeout_ms: jint,
) -> jlong {
    match run(&mut env, |env| {
        let name = string_arg(env, &name)?;
        let timeout = Duration::from_millis(timeout_ms.max(0) as u64);
        let context = ensure_ctx()?;
        let adapter = context.adapter(handle as u64)?;
        let device = runtime().block_on(adapter.find_device_by_name(&name, timeout))?;
        Ok(context.register(device) as jlong)
    }) {
        Some(value) => value,
        None => -1,
    }
}

// ---------------------------------------------------------------------------
// Peripherals
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceName(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    let value = null_on_error!(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.name())
    });
    jstring_or_null(&mut env, value)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceAddress(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    let value = null_on_error!(&mut env, |_| {
        let context = ensure_ctx()?;
        Ok(context.device(handle as u64)?.address())
    });
    jstring_or_null(&mut env, value)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceRssi(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jint {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.rssi()).map(|rssi| rssi as jint)
    }) {
        Some(value) => value,
        None => -127,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceTxPower(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jint {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime()
            .block_on(context.device(handle as u64)?.tx_power())
            .map(|value| value as jint)
    }) {
        Some(value) => value,
        None => -127,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceConnected(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jboolean {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        Ok(context.device(handle as u64)?.connected())
    }) {
        Some(true) => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceMtu(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jint {
    match run(&mut env, |_| {
        let context = ensure_ctx()?;
        Ok(context.device(handle as u64)?.mtu() as jint)
    }) {
        Some(value) => value,
        None => 0,
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceConnect(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    timeout_ms: jint,
) {
    run(&mut env, |_| {
        let context = ensure_ctx()?;
        let timeout = Duration::from_millis(timeout_ms.max(0) as u64);
        runtime()
            .block_on(context.device(handle as u64)?.connect(Some(timeout)))
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceDisconnect(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    run(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.disconnect())
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceDiscoverServices(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    run(&mut env, |_| {
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.discover_services())
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceServices(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jobjectArray {
    let values = match run(&mut env, |_| {
        let context = ensure_ctx()?;
        let services = context.device(handle as u64)?.services();
        Ok(services
            .into_iter()
            .map(|service| format!("{}|{}", service.uuid, service.primary))
            .collect::<Vec<String>>())
    }) {
        Some(values) => values,
        None => return std::ptr::null_mut(),
    };
    strings_return(&mut env, values)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceCharacteristics(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
) -> jobjectArray {
    let values = match run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let context = ensure_ctx()?;
        let device = context.device(handle as u64)?;
        Ok(device
            .services()
            .into_iter()
            .find(|service| service.uuid == service_uuid)
            .map(|service| {
                service
                    .characteristics
                    .into_iter()
                    .map(|characteristic| {
                        let descriptors = characteristic
                            .descriptors
                            .iter()
                            .map(|descriptor| descriptor.uuid.clone())
                            .collect::<Vec<_>>()
                            .join(",");
                        format!(
                            "{}|{}|{}",
                            characteristic.uuid, characteristic.properties, descriptors
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default())
    }) {
        Some(values) => values,
        None => return std::ptr::null_mut(),
    };
    strings_return(&mut env, values)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceRead(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
    characteristic_uuid: JString,
) -> jbyteArray {
    let data = match run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let characteristic_uuid = string_arg(env, &characteristic_uuid)?;
        let context = ensure_ctx()?;
        runtime().block_on(
            context
                .device(handle as u64)?
                .read(&service_uuid, &characteristic_uuid),
        )
    }) {
        Some(data) => data,
        None => return std::ptr::null_mut(),
    };
    bytes_return(&mut env, &data)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceWrite(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
    characteristic_uuid: JString,
    data: JByteArray,
    with_response: jboolean,
) {
    run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let characteristic_uuid = string_arg(env, &characteristic_uuid)?;
        let data = bytes_arg(env, &data)?;
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.write(
            &service_uuid,
            &characteristic_uuid,
            &data,
            with_response != JNI_FALSE,
        ))
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceSubscribe(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
    characteristic_uuid: JString,
) {
    run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let characteristic_uuid = string_arg(env, &characteristic_uuid)?;
        let context = ensure_ctx()?;
        runtime().block_on(
            context
                .device(handle as u64)?
                .subscribe(&service_uuid, &characteristic_uuid),
        )
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceUnsubscribe(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
    characteristic_uuid: JString,
) {
    run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let characteristic_uuid = string_arg(env, &characteristic_uuid)?;
        let context = ensure_ctx()?;
        runtime().block_on(
            context
                .device(handle as u64)?
                .unsubscribe(&service_uuid, &characteristic_uuid),
        )
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceReadDescriptor(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
    characteristic_uuid: JString,
    descriptor_uuid: JString,
) -> jbyteArray {
    let data = match run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let characteristic_uuid = string_arg(env, &characteristic_uuid)?;
        let descriptor_uuid = string_arg(env, &descriptor_uuid)?;
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.read_descriptor(
            &service_uuid,
            &characteristic_uuid,
            &descriptor_uuid,
        ))
    }) {
        Some(data) => data,
        None => return std::ptr::null_mut(),
    };
    bytes_return(&mut env, &data)
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceWriteDescriptor(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    service_uuid: JString,
    characteristic_uuid: JString,
    descriptor_uuid: JString,
    data: JByteArray,
) {
    run(&mut env, |env| {
        let service_uuid = string_arg(env, &service_uuid)?;
        let characteristic_uuid = string_arg(env, &characteristic_uuid)?;
        let descriptor_uuid = string_arg(env, &descriptor_uuid)?;
        let data = bytes_arg(env, &data)?;
        let context = ensure_ctx()?;
        runtime().block_on(context.device(handle as u64)?.write_descriptor(
            &service_uuid,
            &characteristic_uuid,
            &descriptor_uuid,
            &data,
        ))
    });
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeDeviceManufacturerData(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jobjectArray {
    let values = match run(&mut env, |_| {
        let context = ensure_ctx()?;
        let data = runtime().block_on(context.device(handle as u64)?.manufacturer_data())?;
        Ok(data
            .into_iter()
            .map(|(id, payload)| format!("{id}|{}", hex_encode(&payload)))
            .collect::<Vec<String>>())
    }) {
        Some(values) => values,
        None => return std::ptr::null_mut(),
    };
    strings_return(&mut env, values)
}

// ---------------------------------------------------------------------------
// Events and utilities
// ---------------------------------------------------------------------------

/// Blocks up to `timeout_ms` waiting for an event line; returns null on
/// timeout. Lines are tab-separated: `type`, then type-specific fields.
#[no_mangle]
pub extern "system" fn Java_blep_Native_nativePollEvent(
    mut env: JNIEnv,
    _class: JClass,
    timeout_ms: jint,
) -> jstring {
    let line = queue().pop(Duration::from_millis(timeout_ms.max(0) as u64));
    match line {
        Some(line) => jstring_or_null(&mut env, line),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_blep_Native_nativeNormalizeUuid(
    mut env: JNIEnv,
    _class: JClass,
    uuid: JString,
) -> jstring {
    let value = null_on_error!(&mut env, |env| {
        let uuid = string_arg(env, &uuid)?;
        Ok(blep_core::uuid_to_string(blep_core::parse_uuid(&uuid)?))
    });
    jstring_or_null(&mut env, value)
}
