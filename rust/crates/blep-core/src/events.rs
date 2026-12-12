use std::sync::Arc;

/// Events emitted by adapters and peripherals. Delivered on a background
/// thread; consumers must not assume any particular thread.
#[derive(Debug, Clone)]
pub enum Event {
    ScanStarted {
        adapter: u64,
    },
    ScanStopped {
        adapter: u64,
    },
    DeviceFound {
        adapter: u64,
        device: u64,
    },
    DeviceUpdated {
        device: u64,
    },
    DeviceConnected {
        device: u64,
    },
    DeviceDisconnected {
        device: u64,
    },
    Value {
        device: u64,
        service: String,
        characteristic: String,
        data: Vec<u8>,
    },
    AdapterStateChanged {
        adapter: u64,
        powered: bool,
    },
}

pub type EventSink = Arc<dyn Fn(Event) + Send + Sync + 'static>;
