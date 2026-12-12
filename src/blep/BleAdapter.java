package blep;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/** A Bluetooth adapter (radio). Get one from {@link Ble#adapter()}. */
public final class BleAdapter {
    private final long handle;
    private final String name;
    private final String address;

    private volatile boolean scanning;
    private volatile boolean powered;

    private final List<DeviceListener> foundListeners = new CopyOnWriteArrayList<>();
    private final List<DeviceListener> updatedListeners = new CopyOnWriteArrayList<>();
    private final List<Runnable> scanStartListeners = new CopyOnWriteArrayList<>();
    private final List<Runnable> scanStopListeners = new CopyOnWriteArrayList<>();

    BleAdapter(long handle) {
        this.handle = handle;
        this.name = Native.nativeAdapterInfo(handle);
        this.address = Native.nativeAdapterAddress(handle);
        this.powered = Native.nativeAdapterPowered(handle);
        this.scanning = Native.nativeAdapterScanning(handle);
    }

    long handle() {
        return handle;
    }

    /** Human-readable adapter description. */
    public String name() {
        return name;
    }

    /** Adapter Bluetooth address, or an empty string when the OS hides it. */
    public String address() {
        return address;
    }

    /** True when Bluetooth is switched on and permitted. */
    public boolean powered() {
        return powered;
    }

    public boolean scanning() {
        return scanning;
    }

    /** Starts scanning with no filter. */
    public void startScan() {
        startScan(new String[0]);
    }

    /**
     * Starts scanning, optionally restricted to devices advertising one of the
     * given service UUIDs. Accepts short forms such as {@code "180f"}.
     */
    public void startScan(String... serviceUuids) {
        String[] normalized = new String[serviceUuids == null ? 0 : serviceUuids.length];
        for (int index = 0; index < normalized.length; index++) {
            normalized[index] = Ble.uuid(serviceUuids[index]);
        }
        Native.nativeAdapterStartScan(handle, normalized);
        scanning = true;
    }

    public void stopScan() {
        Native.nativeAdapterStopScan(handle);
        scanning = false;
    }

    /** Devices discovered by the current or previous scans. */
    public List<BleDevice> devices() {
        long[] handles = Native.nativeAdapterDevices(handle);
        List<BleDevice> devices = new ArrayList<>(handles.length);
        for (long deviceHandle : handles) {
            if (deviceHandle > 0) {
                devices.add(Ble.device(deviceHandle, handle));
            }
        }
        return Collections.unmodifiableList(devices);
    }

    /** Called once for each newly discovered device. */
    public void onDeviceFound(DeviceListener listener) {
        foundListeners.add(listener);
    }

    /** Called whenever a known device's advertisement changes (e.g. RSSI). */
    public void onDeviceUpdated(DeviceListener listener) {
        updatedListeners.add(listener);
    }

    public void onScanStart(Runnable listener) {
        scanStartListeners.add(listener);
    }

    public void onScanStop(Runnable listener) {
        scanStopListeners.add(listener);
    }

    /**
     * Blocks until a device whose name starts with {@code prefix} is seen, or
     * throws a {@link BlepException} on timeout.
     */
    public BleDevice findByName(String prefix, int timeoutMs) {
        boolean wasScanning = scanning;
        if (!wasScanning) {
            startScan();
        }
        try {
            long found = Native.nativeAdapterFindByName(handle, prefix, Math.max(0, timeoutMs));
            if (found <= 0) {
                throw new BlepException(BlepException.NOT_FOUND,
                        "no device whose name starts with '" + prefix + "'");
            }
            return Ble.device(found, handle);
        } finally {
            if (!wasScanning) {
                stopScan();
            }
        }
    }

    /** Blocks until a device with the given address is seen. */
    public BleDevice findByAddress(String address, int timeoutMs) {
        boolean wasScanning = scanning;
        if (!wasScanning) {
            startScan();
        }
        try {
            long deadline = System.currentTimeMillis() + Math.max(0, timeoutMs);
            while (true) {
                long found = Native.nativeAdapterDeviceByAddress(handle, address);
                if (found > 0) {
                    return Ble.device(found, handle);
                }
                if (System.currentTimeMillis() >= deadline) {
                    throw new BlepException(BlepException.NOT_FOUND,
                            "device " + address + " not seen while scanning");
                }
                try {
                    Thread.sleep(150);
                } catch (InterruptedException interrupted) {
                    Thread.currentThread().interrupt();
                    throw new BlepException(BlepException.TIMEOUT, "interrupted");
                }
            }
        } finally {
            if (!wasScanning) {
                stopScan();
            }
        }
    }

    // ------------------------------------------------------------------
    // Event plumbing
    // ------------------------------------------------------------------

    void setScanning(boolean value) {
        if (scanning == value) {
            return;
        }
        scanning = value;
        if (value) {
            for (Runnable listener : scanStartListeners) {
                guarded(listener);
            }
        } else {
            for (Runnable listener : scanStopListeners) {
                guarded(listener);
            }
        }
    }

    void setPowered(boolean value) {
        powered = value;
    }

    void fireFound(BleDevice device) {
        for (DeviceListener listener : foundListeners) {
            try {
                listener.onDevice(device);
            } catch (Throwable error) {
                report(error);
            }
        }
    }

    void fireUpdated(BleDevice device) {
        for (DeviceListener listener : updatedListeners) {
            try {
                listener.onDevice(device);
            } catch (Throwable error) {
                report(error);
            }
        }
    }

    private static void guarded(Runnable listener) {
        try {
            listener.run();
        } catch (Throwable error) {
            report(error);
        }
    }

    private static void report(Throwable error) {
        System.err.println("[BLEP] listener threw: " + error);
        error.printStackTrace();
    }

    @Override
    public String toString() {
        return "BleAdapter{" + name + ", " + address + "}";
    }
}
