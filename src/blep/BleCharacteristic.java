package blep;

import java.util.Collections;
import java.util.List;

/** A GATT characteristic. Reads, writes and subscriptions delegate to the device. */
public final class BleCharacteristic {
    // GATT property bits (Bluetooth SIG layout).
    public static final int BROADCAST = 0x01;
    public static final int READ = 0x02;
    public static final int WRITE_WITHOUT_RESPONSE = 0x04;
    public static final int WRITE = 0x08;
    public static final int NOTIFY = 0x10;
    public static final int INDICATE = 0x20;
    public static final int AUTHENTICATED_SIGNED_WRITES = 0x40;
    public static final int EXTENDED_PROPERTIES = 0x80;

    private final BleDevice device;
    private final String serviceUuid;
    private final String uuid;
    private final int properties;
    private final List<BleDescriptor> descriptors;

    BleCharacteristic(BleDevice device, String serviceUuid, String uuid, int properties,
            List<BleDescriptor> descriptors) {
        this.device = device;
        this.serviceUuid = serviceUuid;
        this.uuid = uuid;
        this.properties = properties;
        this.descriptors = Collections.unmodifiableList(descriptors);
    }

    public String uuid() {
        return uuid;
    }

    public String serviceUuid() {
        return serviceUuid;
    }

    public BleDevice device() {
        return device;
    }

    public int properties() {
        return properties;
    }

    public boolean canRead() {
        return (properties & READ) != 0;
    }

    public boolean canWrite() {
        return (properties & WRITE) != 0;
    }

    public boolean canWriteCommand() {
        return (properties & WRITE_WITHOUT_RESPONSE) != 0;
    }

    public boolean canNotify() {
        return (properties & NOTIFY) != 0;
    }

    public boolean canIndicate() {
        return (properties & INDICATE) != 0;
    }

    public List<BleDescriptor> descriptors() {
        return descriptors;
    }

    public BleDescriptor descriptor(String uuid) {
        String target = Ble.uuid(uuid);
        for (BleDescriptor descriptor : descriptors) {
            if (descriptor.uuid().equals(target)) {
                return descriptor;
            }
        }
        throw new BlepException(BlepException.NOT_FOUND,
                "descriptor " + uuid + " not found on characteristic " + this.uuid);
    }

    public byte[] read() {
        return device.read(serviceUuid, uuid);
    }

    public void write(byte[] data) {
        device.write(serviceUuid, uuid, data);
    }

    public void writeCommand(byte[] data) {
        device.writeCommand(serviceUuid, uuid, data);
    }

    public void subscribe(DataListener listener) {
        device.subscribe(serviceUuid, uuid, listener);
    }

    public void unsubscribe() {
        device.unsubscribe(serviceUuid, uuid);
    }

    @Override
    public String toString() {
        return "BleCharacteristic{" + uuid + ", props=0x" + Integer.toHexString(properties) + "}";
    }
}
