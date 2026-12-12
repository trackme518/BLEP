package blep;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;

/** A discovered BLE peripheral. */
public final class BleDevice {
    private final long handle;
    private final long adapterHandle;

    private volatile String name = "";
    private volatile String address;
    private volatile int rssi = -127;
    private volatile int txPower = -127;
    private volatile boolean connected;
    private volatile List<BleService> services;

    private final Map<String, DataListener> subscriptions = new ConcurrentHashMap<>();
    private final List<ConnectListener> connectListeners = new CopyOnWriteArrayList<>();
    private final List<DisconnectListener> disconnectListeners = new CopyOnWriteArrayList<>();

    BleDevice(long handle, long adapterHandle) {
        this.handle = handle;
        this.adapterHandle = adapterHandle;
        this.address = Native.nativeDeviceAddress(handle);
        refresh();
    }

    long handle() {
        return handle;
    }

    long adapterHandle() {
        return adapterHandle;
    }

    /** Advertised name, or an empty string for unnamed devices. */
    public String name() {
        if (name == null || name.isEmpty()) {
            try {
                name = Native.nativeDeviceName(handle);
            } catch (Throwable ignored) {
                // Not fatal: the device may have gone away.
            }
        }
        return name == null ? "" : name;
    }

    /** Platform address (MAC on Windows/Linux, synthesized UUID on macOS). */
    public String address() {
        return address;
    }

    /** Last known signal strength in dBm. */
    public int rssi() {
        return rssi;
    }

    public int txPower() {
        return txPower;
    }

    public boolean connected() {
        return connected;
    }

    public int mtu() {
        return Native.nativeDeviceMtu(handle);
    }

    /**
     * Connects and discovers services. Blocks until connected or the timeout
     * elapses; throws {@link BlepException} on failure.
     */
    public void connect() {
        connect(15000);
    }

    public void connect(int timeoutMs) {
        Native.nativeDeviceConnect(handle, Math.max(1, timeoutMs));
        services = null;
        setConnected(true);
    }

    public void disconnect() {
        try {
            Native.nativeDeviceDisconnect(handle);
        } finally {
            services = null;
            setConnected(false);
        }
    }

    /** Re-runs GATT service discovery. Rarely needed; connect() does it. */
    public void discoverServices() {
        Native.nativeDeviceDiscoverServices(handle);
        services = null;
    }

    /** Services discovered on the connected device. */
    public List<BleService> services() {
        List<BleService> cached = services;
        if (cached != null) {
            return cached;
        }
        String[] lines = Native.nativeDeviceServices(handle);
        List<BleService> parsed = new ArrayList<>(lines.length);
        for (String line : lines) {
            String[] parts = line.split("\\|", 2);
            if (parts.length == 2) {
                parsed.add(new BleService(this, parts[0], Boolean.parseBoolean(parts[1])));
            }
        }
        services = Collections.unmodifiableList(parsed);
        return services;
    }

    public BleService service(String uuid) {
        String target = Ble.uuid(uuid);
        for (BleService service : services()) {
            if (service.uuid().equals(target)) {
                return service;
            }
        }
        throw new BlepException(BlepException.NOT_FOUND, "service " + uuid + " not found");
    }

    /** Finds a characteristic by UUID across all services. */
    public BleCharacteristic characteristic(String uuid) {
        String target = Ble.uuid(uuid);
        for (BleService service : services()) {
            for (BleCharacteristic characteristic : service.characteristics()) {
                if (characteristic.uuid().equals(target)) {
                    return characteristic;
                }
            }
        }
        throw new BlepException(BlepException.NOT_FOUND,
                "characteristic " + uuid + " not found");
    }

    public byte[] read(String characteristicUuid) {
        BleCharacteristic characteristic = characteristic(characteristicUuid);
        return characteristic.read();
    }

    public byte[] read(String serviceUuid, String characteristicUuid) {
        return Native.nativeDeviceRead(handle, Ble.uuid(serviceUuid), Ble.uuid(characteristicUuid));
    }

    public byte[] read(BleCharacteristic characteristic) {
        return read(characteristic.serviceUuid(), characteristic.uuid());
    }

    public void write(String characteristicUuid, byte[] data) {
        BleCharacteristic characteristic = characteristic(characteristicUuid);
        characteristic.write(data);
    }

    public void write(String serviceUuid, String characteristicUuid, byte[] data) {
        Native.nativeDeviceWrite(handle, Ble.uuid(serviceUuid), Ble.uuid(characteristicUuid),
                data, true);
    }

    public void writeCommand(String characteristicUuid, byte[] data) {
        BleCharacteristic characteristic = characteristic(characteristicUuid);
        characteristic.writeCommand(data);
    }

    public void writeCommand(String serviceUuid, String characteristicUuid, byte[] data) {
        Native.nativeDeviceWrite(handle, Ble.uuid(serviceUuid), Ble.uuid(characteristicUuid),
                data, false);
    }

    public void write(BleCharacteristic characteristic, byte[] data) {
        write(characteristic.serviceUuid(), characteristic.uuid(), data);
    }

    public void writeCommand(BleCharacteristic characteristic, byte[] data) {
        writeCommand(characteristic.serviceUuid(), characteristic.uuid(), data);
    }

    public void subscribe(String characteristicUuid, DataListener listener) {
        BleCharacteristic characteristic = characteristic(characteristicUuid);
        characteristic.subscribe(listener);
    }

    public void subscribe(String serviceUuid, String characteristicUuid, DataListener listener) {
        String service = Ble.uuid(serviceUuid);
        String characteristic = Ble.uuid(characteristicUuid);
        Native.nativeDeviceSubscribe(handle, service, characteristic);
        subscriptions.put(key(service, characteristic), listener);
    }

    public void subscribe(BleCharacteristic characteristic, DataListener listener) {
        subscribe(characteristic.serviceUuid(), characteristic.uuid(), listener);
    }

    public void unsubscribe(String characteristicUuid) {
        BleCharacteristic characteristic = characteristic(characteristicUuid);
        characteristic.unsubscribe();
    }

    public void unsubscribe(String serviceUuid, String characteristicUuid) {
        String service = Ble.uuid(serviceUuid);
        String characteristic = Ble.uuid(characteristicUuid);
        Native.nativeDeviceUnsubscribe(handle, service, characteristic);
        subscriptions.remove(key(service, characteristic));
    }

    public void unsubscribe(BleCharacteristic characteristic) {
        unsubscribe(characteristic.serviceUuid(), characteristic.uuid());
    }

    /** Manufacturer-specific advertisement data, keyed by company id. */
    public Map<Integer, byte[]> manufacturerData() {
        String[] lines = Native.nativeDeviceManufacturerData(handle);
        Map<Integer, byte[]> data = new LinkedHashMap<>();
        for (String line : lines) {
            String[] parts = line.split("\\|", 2);
            if (parts.length == 2) {
                data.put(Integer.parseInt(parts[0]), Ble.bytes(parts[1]));
            }
        }
        return Collections.unmodifiableMap(data);
    }

    public void onConnect(ConnectListener listener) {
        connectListeners.add(listener);
    }

    public void onDisconnect(DisconnectListener listener) {
        disconnectListeners.add(listener);
    }

    // ------------------------------------------------------------------
    // Event plumbing
    // ------------------------------------------------------------------

    void refresh() {
        try {
            name = Native.nativeDeviceName(handle);
        } catch (Throwable ignored) {
            // Advertisement data can be momentarily unavailable.
        }
        try {
            rssi = Native.nativeDeviceRssi(handle);
        } catch (Throwable ignored) {
        }
        try {
            txPower = Native.nativeDeviceTxPower(handle);
        } catch (Throwable ignored) {
        }
    }

    void setConnected(boolean value) {
        if (connected == value) {
            return;
        }
        connected = value;
        if (!value) {
            services = null;
        }
        if (value) {
            for (ConnectListener listener : connectListeners) {
                try {
                    listener.onConnect(this);
                } catch (Throwable error) {
                    report(error);
                }
            }
        } else {
            for (DisconnectListener listener : disconnectListeners) {
                try {
                    listener.onDisconnect(this);
                } catch (Throwable error) {
                    report(error);
                }
            }
        }
    }

    void fireData(String service, String characteristic, byte[] data) {
        DataListener listener = subscriptions.get(key(service, characteristic));
        if (listener == null) {
            return;
        }
        try {
            listener.onData(data);
        } catch (Throwable error) {
            report(error);
        }
    }

    private static String key(String service, String characteristic) {
        return service + "|" + characteristic;
    }

    private static void report(Throwable error) {
        System.err.println("[BLEP] listener threw: " + error);
        error.printStackTrace();
    }

    @Override
    public String toString() {
        return "BleDevice{" + (name().isEmpty() ? "<unnamed>" : name()) + ", " + address + "}";
    }
}
