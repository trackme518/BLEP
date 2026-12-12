package blep;

/** Called when a device disconnects, including unexpected disconnects. */
@FunctionalInterface
public interface DisconnectListener {
    void onDisconnect(BleDevice device);
}
