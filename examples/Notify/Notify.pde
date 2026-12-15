import blep.*;

// Change NAME to the prefix of your device.
final String NAME = "ESP";

BleAdapter adapter;
BleDevice device;
byte[] last;
int count;

void setup() {
  size(520, 240);
  textSize(12);
  Ble.start();
  adapter = Ble.adapter();
  adapter.startScan();
  try {
    device = adapter.findByName(NAME, 10000);
  } catch (BlepException error) {
    device = null;
  }
  adapter.stopScan();
  if (device == null) {
    println("no device starting with " + NAME);
    return;
  }
  device.connect();
  for (BleService service : device.services()) {
    for (BleCharacteristic characteristic : service.characteristics()) {
      if (characteristic.canNotify() || characteristic.canIndicate()) {
        device.subscribe(characteristic, data -> {
          last = data;
          count++;
        });
        println("subscribed to " + characteristic.uuid());
        return;
      }
    }
  }
}

void draw() {
  background(20);
  fill(235);
  text("BLEP notifications", 16, 24);
  if (device == null || !device.connected()) {
    text("not connected", 16, 48);
    return;
  }
  text(device.name() + "   mtu " + device.mtu(), 16, 48);
  text("count " + count, 16, 66);
  text(last == null ? "waiting..." : Ble.hex(last), 16, 84);
}

void exit() {
  if (device != null) device.disconnect();
  Ble.stop();
  super.exit();
}
