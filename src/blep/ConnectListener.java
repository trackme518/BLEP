package blep;

/** Called when a device connects. */
@FunctionalInterface
public interface ConnectListener {
    void onConnect(BleDevice device);
}
