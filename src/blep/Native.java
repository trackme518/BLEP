package blep;

import java.io.File;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;

/**
 * Low-level JNI declarations. Not part of the public API; use {@link Ble},
 * {@link BleAdapter} and {@link BleDevice} instead.
 */
final class Native {
    private Native() {
    }

    static {
        load();
    }

    private static void load() {
        String explicit = System.getProperty("blep.library.path");
        if (explicit != null && !explicit.isEmpty()) {
            File file = new File(explicit);
            if (file.isDirectory()) {
                String name = System.mapLibraryName("blep");
                if (name.endsWith(".jnilib")) {
                    name = name.substring(0, name.length() - ".jnilib".length()) + ".dylib";
                }
                file = new File(file, name);
            }
            System.load(file.getAbsolutePath());
            return;
        }

        try {
            System.loadLibrary("blep");
            return;
        } catch (UnsatisfiedLinkError ignored) {
            // Fall through to the Processing library layout.
        }

        try {
            File location = new File(
                    URLDecoder.decode(
                            Native.class.getProtectionDomain().getCodeSource().getLocation().getPath(),
                            StandardCharsets.UTF_8));
            File root = location.isFile() ? location.getParentFile() : location;
            File library = new File(root, platformFolder() + File.separator + System.mapLibraryName("blep"));
            if (!library.isFile()) {
                throw new UnsatisfiedLinkError("BLEP native library not found at " + library);
            }
            System.load(library.getAbsolutePath());
        } catch (UnsatisfiedLinkError error) {
            throw error;
        } catch (Exception error) {
            throw new UnsatisfiedLinkError("could not load the BLEP native library: " + error);
        }
    }

    private static String platformFolder() {
        String os = System.getProperty("os.name", "").toLowerCase();
        String arch = System.getProperty("os.arch", "").toLowerCase();
        String platform;
        if (os.contains("mac") || os.contains("darwin")) {
            platform = "macos";
        } else if (os.contains("win")) {
            platform = "windows";
        } else {
            platform = "linux";
        }

        String cpu;
        if (arch.equals("aarch64") || arch.equals("arm64")) {
            cpu = "aarch64";
        } else if (platform.equals("macos")) {
            cpu = "x86_64";
        } else {
            cpu = arch.contains("64") ? "amd64" : arch;
        }
        return platform + "-" + cpu;
    }

    static native void nativeInit();

    static native String nativeVersion();

    static native void nativeShutdown();

    static native int nativeAdapterCount();

    static native long nativeAdapterHandle(int index);

    static native String nativeAdapterInfo(long adapter);

    static native String nativeAdapterAddress(long adapter);

    static native boolean nativeAdapterPowered(long adapter);

    static native void nativeAdapterStartScan(long adapter, String[] services);

    static native void nativeAdapterStopScan(long adapter);

    static native boolean nativeAdapterScanning(long adapter);

    static native long[] nativeAdapterDevices(long adapter);

    static native long nativeAdapterDevice(long adapter, long device);

    static native long nativeAdapterDeviceByAddress(long adapter, String address);

    static native long nativeAdapterFindByName(long adapter, String name, int timeoutMs);

    static native String nativeDeviceName(long device);

    static native String nativeDeviceAddress(long device);

    static native int nativeDeviceRssi(long device);

    static native int nativeDeviceTxPower(long device);

    static native boolean nativeDeviceConnected(long device);

    static native int nativeDeviceMtu(long device);

    static native void nativeDeviceConnect(long device, int timeoutMs);

    static native void nativeDeviceDisconnect(long device);

    static native void nativeDeviceDiscoverServices(long device);

    static native String[] nativeDeviceServices(long device);

    static native String[] nativeDeviceCharacteristics(long device, String service);

    static native byte[] nativeDeviceRead(long device, String service, String characteristic);

    static native void nativeDeviceWrite(long device, String service, String characteristic,
            byte[] data, boolean withResponse);

    static native void nativeDeviceSubscribe(long device, String service, String characteristic);

    static native void nativeDeviceUnsubscribe(long device, String service, String characteristic);

    static native byte[] nativeDeviceReadDescriptor(long device, String service,
            String characteristic, String descriptor);

    static native void nativeDeviceWriteDescriptor(long device, String service,
            String characteristic, String descriptor, byte[] data);

    static native String[] nativeDeviceManufacturerData(long device);

    static native String nativePollEvent(int timeoutMs);

    static native String nativeNormalizeUuid(String uuid);
}
