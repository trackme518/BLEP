package blep;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** A GATT service on a connected device. */
public final class BleService {
    private final BleDevice device;
    private final String uuid;
    private final boolean primary;
    private volatile List<BleCharacteristic> characteristics;

    BleService(BleDevice device, String uuid, boolean primary) {
        this.device = device;
        this.uuid = uuid;
        this.primary = primary;
    }

    public String uuid() {
        return uuid;
    }

    public boolean primary() {
        return primary;
    }

    public BleDevice device() {
        return device;
    }

    public List<BleCharacteristic> characteristics() {
        List<BleCharacteristic> cached = characteristics;
        if (cached != null) {
            return cached;
        }
        String[] lines = Native.nativeDeviceCharacteristics(device.handle(), uuid);
        List<BleCharacteristic> parsed = new ArrayList<>(lines.length);
        for (String line : lines) {
            String[] parts = line.split("\\|", 3);
            if (parts.length < 2) {
                continue;
            }
            int properties;
            try {
                properties = Integer.parseInt(parts[1]);
            } catch (NumberFormatException ignored) {
                properties = 0;
            }
            List<BleDescriptor> descriptors = new ArrayList<>();
            if (parts.length == 3 && !parts[2].isEmpty()) {
                for (String descriptorUuid : parts[2].split(",")) {
                    if (!descriptorUuid.isEmpty()) {
                        descriptors.add(new BleDescriptor(device, uuid, parts[0], descriptorUuid));
                    }
                }
            }
            parsed.add(new BleCharacteristic(device, uuid, parts[0], properties, descriptors));
        }
        characteristics = Collections.unmodifiableList(parsed);
        return characteristics;
    }

    public BleCharacteristic characteristic(String uuid) {
        String target = Ble.uuid(uuid);
        for (BleCharacteristic characteristic : characteristics()) {
            if (characteristic.uuid().equals(target)) {
                return characteristic;
            }
        }
        throw new BlepException(BlepException.NOT_FOUND,
                "characteristic " + uuid + " not found in service " + this.uuid);
    }

    @Override
    public String toString() {
        return "BleService{" + uuid + "}";
    }
}
