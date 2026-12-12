package blep;

/** A GATT descriptor on a characteristic. */
public final class BleDescriptor {
    private final BleDevice device;
    private final String serviceUuid;
    private final String characteristicUuid;
    private final String uuid;

    BleDescriptor(BleDevice device, String serviceUuid, String characteristicUuid, String uuid) {
        this.device = device;
        this.serviceUuid = serviceUuid;
        this.characteristicUuid = characteristicUuid;
        this.uuid = uuid;
    }

    public String uuid() {
        return uuid;
    }

    public byte[] read() {
        return Native.nativeDeviceReadDescriptor(device.handle(), serviceUuid,
                characteristicUuid, uuid);
    }

    public void write(byte[] data) {
        Native.nativeDeviceWriteDescriptor(device.handle(), serviceUuid,
                characteristicUuid, uuid, data);
    }

    @Override
    public String toString() {
        return "BleDescriptor{" + uuid + "}";
    }
}
