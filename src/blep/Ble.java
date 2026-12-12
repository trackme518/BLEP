package blep;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Entry point for BLEP. Typical Processing sketch:
 *
 * <pre>
 * import blep.*;
 *
 * BleDevice sensor;
 *
 * void setup() {
 *   Ble.start();
 *   Ble.adapter().onDeviceFound(d -&gt; {
 *     if (d.name().startsWith("ESP")) sensor = d;
 *   });
 *   Ble.adapter().startScan();
 * }
 *
 * void draw() {
 *   if (sensor != null &amp;&amp; !sensor.connected()) sensor.connect();
 * }
 * </pre>
 */
public final class Ble {
    private static final Map<Long, BleAdapter> adapters = new ConcurrentHashMap<>();
    private static final Map<Long, BleDevice> devices = new ConcurrentHashMap<>();

    private static volatile boolean started;
    private static volatile boolean running;
    private static volatile Thread pump;

    private Ble() {
    }

    /** Starts the BLEP runtime and the event pump. Safe to call repeatedly. */
    public static synchronized void start() {
        if (started) {
            return;
        }
        Native.nativeInit();
        adapters.clear();
        devices.clear();
        int count = Native.nativeAdapterCount();
        for (int index = 0; index < count; index++) {
            long handle = Native.nativeAdapterHandle(index);
            if (handle > 0) {
                adapters.put(handle, new BleAdapter(handle));
            }
        }
        running = true;
        Thread thread = new Thread(Ble::pumpLoop, "BLEP-events");
        thread.setDaemon(true);
        thread.start();
        pump = thread;
        started = true;
    }

    /** Stops scanning and the event pump. Call from {@code dispose()} if you like. */
    public static synchronized void stop() {
        if (!started) {
            return;
        }
        running = false;
        Native.nativeShutdown();
        started = false;
        adapters.clear();
        devices.clear();
    }

    public static boolean started() {
        return started;
    }

    /** All Bluetooth adapters on this machine. */
    public static List<BleAdapter> adapters() {
        start();
        return Collections.unmodifiableList(new ArrayList<>(adapters.values()));
    }

    /** The first adapter (almost always the built-in one). */
    public static BleAdapter adapter() {
        List<BleAdapter> all = adapters();
        if (all.isEmpty()) {
            throw new BlepException(BlepException.ADAPTER_UNAVAILABLE,
                    "no Bluetooth adapter found");
        }
        return all.get(0);
    }

    public static BleAdapter adapter(int index) {
        List<BleAdapter> all = adapters();
        if (index < 0 || index >= all.size()) {
            throw new BlepException(BlepException.NOT_FOUND,
                    "no adapter at index " + index);
        }
        return all.get(index);
    }

    /**
     * Scans for {@code milliseconds}, stops, and returns everything found.
     * Blocks the calling thread; in Processing prefer {@code startScan()} plus
     * {@code onDeviceFound(...)}.
     */
    public static List<BleDevice> scan(int milliseconds) {
        BleAdapter adapter = adapter();
        adapter.startScan();
        try {
            Thread.sleep(Math.max(0, milliseconds));
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        }
        adapter.stopScan();
        return adapter.devices();
    }

    /** Scans until a device whose advertised name starts with {@code prefix} appears. */
    public static BleDevice findByName(String prefix, int timeoutMs) {
        BleAdapter adapter = adapter();
        adapter.startScan();
        try {
            return adapter.findByName(prefix, timeoutMs);
        } finally {
            adapter.stopScan();
        }
    }

    /** Scans until a device with the given address appears. */
    public static BleDevice findByAddress(String address, int timeoutMs) {
        BleAdapter adapter = adapter();
        adapter.startScan();
        try {
            return adapter.findByAddress(address, timeoutMs);
        } finally {
            adapter.stopScan();
        }
    }

    /** Normalizes a UUID: {@code "180f"} and {@code "0x180F"} become the full form. */
    public static String uuid(String uuid) {
        return Native.nativeNormalizeUuid(uuid);
    }

    /** Lowercase hex string for a byte array. */
    public static String hex(byte[] data) {
        if (data == null) {
            return "";
        }
        StringBuilder builder = new StringBuilder(data.length * 2);
        for (byte value : data) {
            builder.append(Character.forDigit((value >> 4) & 0x0f, 16));
            builder.append(Character.forDigit(value & 0x0f, 16));
        }
        return builder.toString();
    }

    /** Parses a hex string, ignoring spaces, colons, dashes and commas. */
    public static byte[] bytes(String hex) {
        if (hex == null) {
            return new byte[0];
        }
        String clean = hex.replaceAll("[\\s:,\\-]", "");
        if ((clean.length() & 1) != 0) {
            throw new BlepException(BlepException.INVALID_ARGUMENT,
                    "hex string must have an even number of digits");
        }
        byte[] data = new byte[clean.length() / 2];
        for (int index = 0; index < data.length; index++) {
            int high = Character.digit(clean.charAt(index * 2), 16);
            int low = Character.digit(clean.charAt(index * 2 + 1), 16);
            if (high < 0 || low < 0) {
                throw new BlepException(BlepException.INVALID_ARGUMENT,
                        "invalid hex string: " + hex);
            }
            data[index] = (byte) ((high << 4) | low);
        }
        return data;
    }

    public static String version() {
        return Native.nativeVersion();
    }

    // ------------------------------------------------------------------
    // Internals
    // ------------------------------------------------------------------

    static BleAdapter adapterFor(long handle) {
        return adapters.get(handle);
    }

    static BleDevice device(long handle, long adapterHandle) {
        BleDevice existing = devices.get(handle);
        if (existing != null) {
            return existing;
        }
        BleDevice created = new BleDevice(handle, adapterHandle);
        BleDevice raced = devices.putIfAbsent(handle, created);
        return raced != null ? raced : created;
    }

    static BleDevice deviceOrNull(long handle) {
        return devices.get(handle);
    }

    private static void pumpLoop() {
        while (running) {
            String line;
            try {
                line = Native.nativePollEvent(200);
            } catch (Throwable error) {
                if (running) {
                    System.err.println("[BLEP] event pump stopped: " + error);
                }
                return;
            }
            if (line == null || line.isEmpty()) {
                continue;
            }
            try {
                dispatch(line);
            } catch (Throwable error) {
                System.err.println("[BLEP] failed to dispatch event '" + line + "': " + error);
            }
        }
    }

    private static void dispatch(String line) {
        String[] parts = line.split("\t", -1);
        if (parts.length == 0) {
            return;
        }
        switch (parts[0]) {
            case "scan_start": {
                BleAdapter adapter = adapterFor(Long.parseLong(parts[1]));
                if (adapter != null) {
                    adapter.setScanning(true);
                }
                break;
            }
            case "scan_stop": {
                BleAdapter adapter = adapterFor(Long.parseLong(parts[1]));
                if (adapter != null) {
                    adapter.setScanning(false);
                }
                break;
            }
            case "power": {
                BleAdapter adapter = adapterFor(Long.parseLong(parts[1]));
                if (adapter != null) {
                    adapter.setPowered(parts[2].equals("1"));
                }
                break;
            }
            case "found": {
                long adapterHandle = Long.parseLong(parts[1]);
                long deviceId = Long.parseLong(parts[2]);
                long handle = Native.nativeAdapterDevice(adapterHandle, deviceId);
                BleAdapter adapter = adapterFor(adapterHandle);
                if (handle > 0 && adapter != null) {
                    adapter.fireFound(device(handle, adapterHandle));
                }
                break;
            }
            case "updated": {
                BleDevice device = deviceOrNull(Long.parseLong(parts[1]));
                if (device != null) {
                    device.refresh();
                    BleAdapter adapter = adapterFor(device.adapterHandle());
                    if (adapter != null) {
                        adapter.fireUpdated(device);
                    }
                }
                break;
            }
            case "connected": {
                BleDevice device = deviceOrNull(Long.parseLong(parts[1]));
                if (device != null) {
                    device.setConnected(true);
                }
                break;
            }
            case "disconnected": {
                BleDevice device = deviceOrNull(Long.parseLong(parts[1]));
                if (device != null) {
                    device.setConnected(false);
                }
                break;
            }
            case "value": {
                BleDevice device = deviceOrNull(Long.parseLong(parts[1]));
                if (device != null) {
                    device.fireData(parts[2], parts[3], bytes(parts[4]));
                }
                break;
            }
            default:
                break;
        }
    }
}
