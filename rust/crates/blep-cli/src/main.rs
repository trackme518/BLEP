use std::sync::Arc;
use std::time::Duration;

use blep_core::{Adapter, Backend, Peripheral};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("scan");

    match run(command, &args[1..]).await {
        Ok(()) => {}
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}

async fn run(command: &str, args: &[String]) -> blep_core::Result<()> {
    let heartbeat = Arc::new(|event: blep_core::Event| {
        if let blep_core::Event::AdapterStateChanged { powered, .. } = event {
            eprintln!("[adapter] powered={powered}");
        }
    });
    let backend = Backend::new(heartbeat).await?;
    let adapters = backend.adapters().await?;
    if adapters.is_empty() {
        return Err(blep_core::BleError::new(
            blep_core::ErrorCode::AdapterUnavailable,
            "no Bluetooth adapter found",
        ));
    }
    let adapter = &adapters[0];

    match command {
        "adapters" => {
            for (index, adapter) in adapters.iter().enumerate() {
                println!(
                    "[{index}] {} address={:?} powered={}",
                    adapter.info().await?,
                    adapter.address().await?,
                    adapter.is_powered_on().await?
                );
            }
        }
        "scan" => {
            let seconds: f64 = args
                .first()
                .and_then(|value| value.parse().ok())
                .unwrap_or(5.0);
            println!("scanning for {seconds}s...");
            let devices = adapter.scan_for(Duration::from_secs_f64(seconds)).await?;
            print_devices(&devices).await;
        }
        "name" => {
            let name = args.first().ok_or_else(|| {
                blep_core::BleError::invalid_argument("usage: blep name <prefix>")
            })?;
            adapter.start_scan(Vec::new()).await?;
            let device = adapter
                .find_device_by_name(name, Duration::from_secs(20))
                .await?;
            println!("found {} ({})", device.name().await?, device.address());
            adapter.stop_scan().await?;
        }
        "read" => {
            let address = args.first().ok_or_else(|| {
                blep_core::BleError::invalid_argument(
                    "usage: blep read <address> <service> <characteristic>",
                )
            })?;
            let service = args.get(1).ok_or_else(|| {
                blep_core::BleError::invalid_argument("missing service UUID")
            })?;
            let characteristic = args.get(2).ok_or_else(|| {
                blep_core::BleError::invalid_argument("missing characteristic UUID")
            })?;

            let device = find_by_address(adapter, address).await?;
            println!("connecting to {}...", device.address());
            device.connect(Some(Duration::from_secs(15))).await?;
            print_services(&device);
            let value = device.read(service, characteristic).await?;
            println!("value: {}", hex(&value));
            device.disconnect().await?;
        }
        other => {
            return Err(blep_core::BleError::invalid_argument(format!(
                "unknown command '{other}'; try adapters | scan [seconds] | name <prefix> | read <address> <service> <characteristic>"
            )));
        }
    }
    Ok(())
}

async fn find_by_address(adapter: &Arc<Adapter>, address: &str) -> blep_core::Result<Arc<Peripheral>> {
    if let Some(device) = adapter.device_by_address(&address.to_uppercase()) {
        return Ok(device);
    }
    adapter.start_scan(Vec::new()).await?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(device) = adapter.device_by_address(&address.to_uppercase()) {
            adapter.stop_scan().await?;
            return Ok(device);
        }
        if tokio::time::Instant::now() >= deadline {
            adapter.stop_scan().await?;
            return Err(blep_core::BleError::not_found(format!(
                "device {address} not seen while scanning"
            )));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn print_devices(devices: &[Arc<Peripheral>]) {
    if devices.is_empty() {
        println!("no devices found");
        return;
    }
    for device in devices {
        let name = device.name().await.unwrap_or_default();
        let rssi = device.rssi().await.unwrap_or(-127);
        println!(
            "{:<20} {:<18} rssi={:<4}",
            if name.is_empty() { "<unnamed>" } else { &name },
            device.address(),
            rssi
        );
    }
}

fn print_services(device: &Peripheral) {
    for service in device.services() {
        println!("service {}", service.uuid);
        for characteristic in service.characteristics {
            println!(
                "  characteristic {} props=0x{:02x}",
                characteristic.uuid, characteristic.properties
            );
        }
    }
}

fn hex(data: &[u8]) -> String {
    data.iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}
