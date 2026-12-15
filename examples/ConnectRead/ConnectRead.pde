import blep.*;

// Change NAME to the prefix of your device.
final String NAME = "ESP";

BleAdapter adapter;
BleDevice device;
String value = "-";

void setup() {
  size(520, 360);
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
  println("connecting to " + device.name());
  device.connect();
  println("connected, " + device.services().size() + " services");
  for (BleService service : device.services()) {
    println("service " + service.uuid());
    for (BleCharacteristic characteristic : service.characteristics()) {
      println("  " + characteristic.uuid()
        + " read=" + characteristic.canRead()
        + " write=" + characteristic.canWrite()
        + " notify=" + characteristic.canNotify());
    }
  }
}

void draw() {
  background(20);
  fill(235);
  text("BLEP connect + read", 16, 24);
  if (device == null || !device.connected()) {
    text("not connected", 16, 48);
    return;
  }
  text(device.name() + "   " + device.address(), 16, 48);
  text("mtu " + device.mtu(), 16, 66);
  text("value " + value, 16, 84);
  text("click to read the first readable characteristic", 16, 110);
}

void mousePressed() {
  if (device == null || !device.connected()) return;
  for (BleService service : device.services()) {
    for (BleCharacteristic characteristic : service.characteristics()) {
      if (characteristic.canRead()) {
        byte[] data = characteristic.read();
        value = Ble.hex(data);
        return;
      }
    }
  }
}

void keyPressed() {
  if (device != null) device.disconnect();
}

void exit() {
  if (device != null) device.disconnect();
  Ble.stop();
  super.exit();
}
