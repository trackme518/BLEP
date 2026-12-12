package blep;

/** Called whenever a subscribed characteristic sends a notification. */
@FunctionalInterface
public interface DataListener {
    void onData(byte[] data);
}
