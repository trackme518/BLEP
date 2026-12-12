package blep;

/** Called when a device is discovered or updated during a scan. */
@FunctionalInterface
public interface DeviceListener {
    void onDevice(BleDevice device);
}
