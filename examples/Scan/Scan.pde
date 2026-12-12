import blep.*;

BleAdapter adapter;

void setup() {
  size(520, 360);
  textSize(12);
  Ble.start();
  adapter = Ble.adapter();
  adapter.onDeviceFound(device ->
    println("found " + device.name() + "  " + device.address() + "  rssi " + device.rssi()));
  adapter.startScan();
}

void draw() {
  background(20);
  fill(235);
  text("BLEP scan - " + adapter.devices().size() + " device(s)", 16, 24);
  float y = 48;
  for (BleDevice device : adapter.devices()) {
    text(device.name() + "   " + device.address() + "   " + device.rssi(), 16, y);
    y += 18;
    if (y > height - 16) break;
  }
}

void exit() {
  Ble.stop();
  super.exit();
}
