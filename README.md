# R10 Lights

Control Alienware Aurora R10 case lighting on Linux with a Rust desktop app and command-line tool. Choose a solid colour, create a breathing effect, cycle through colours or set each controller zone separately.

[Build and install](#build-and-install) · [Command line](#command-line) · [Hardware and verification](#hardware-and-verification)

Open **R10 Lights** in your desktop launcher or run `r10-lights`.
Choose a colour and brightness, then click **Apply lighting**. Allow about 2 seconds.
**Lights off** sends zero brightness. Click **Apply lighting** with brightness above zero to turn the lights back on.

![R10 Lights desktop window](preview.png)

## Hardware and verification

The target is an Alienware Aurora Ryzen Edition R10 on x86-64 Linux with the AW-ELC USB controller `187c:0550`, platform `0809`, and four reported zone IDs. The app checks the USB ID and platform, uses the existing Linux hidraw driver, and locks the controller during each transaction. Close other RGB tools first.

Tested on a Lunar Light R10 running Pop!_OS 24.04 with controller firmware 1.1.6. A grouped purple command at 40% lit the front oval and side ALIENWARE lettering purple. The power button was lit, but its exact colour was unclear. Actual brightness was not measured.

The preview assumes zone 0 for the oval and 1 for the button, based on a related [Aurora R12 mapping](https://github.com/T-Troll/alienfx-tools/blob/master/alienrgb-gui/Mappings/devices.csv). Individual zone assignments, animations and lights-off remain unverified on the R10. Some IDs may have no visible LED.

The preview shows the chosen settings. There is no hardware colour readback. The app uses the temporary slot 0xFFFF and never programs startup profiles. Settings may reset after sleep, a restart, or a change in power state. No background service is installed. The last colour command acknowledged by the controller is stored in `~/.config/r10-lights/last` (or under XDG_CONFIG_HOME). Switching off or changing brightness alone leaves that file unchanged.

## Command line

```sh
r10-lights status
r10-lights solid A020FF 40
r10-lights brightness 60
r10-lights off
r10-lights restore
```

To identify the LEDs, try `r10-lights zones FF0000 00FF00 0000FF FFAA00 40`. This requests red, green, blue and amber for IDs 0 through 3 respectively. Return to purple with `r10-lights solid A020FF 40`. For effects, use `r10-lights breathe 00BBFF 40` or `r10-lights cycle 40`.

## Build and install

Use Git, a recent stable Rust toolchain (tested with 1.95) and a Linux desktop with OpenGL. Run these commands as your normal user.

```sh
git clone https://github.com/bhanuprassad/r10-lights.git
cd r10-lights
cargo test --locked
./install-local.sh
```

The script installs a binary in ~/.local/bin, a launcher in ~/.local/share/applications and an SVG icon in ~/.local/share/icons. For a terminal-only build use `cargo build --release --locked --no-default-features` and run `target/release/r10-lights status`.

Install this udev rule once to let the active local desktop user open the controller.

```sh
sudo install -m 0644 70-r10-lights.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
for d in /sys/class/hidraw/hidraw*; do
    if grep -qx 'HID_ID=0003:0000187C:00000550' "$d/device/uevent"; then
        sudo udevadm trigger --action=change --settle "$d"
    fi
done
~/.local/bin/r10-lights status
```

If access fails, check your active desktop session and the device ACL. For troubleshooting, `R10_TRACE=1 r10-lights status` prints the configuration and firmware replies. A play response with status 0xFF means the firmware rejected the pattern. The alternative direct colour command 0x27 was rejected on the development machine and is excluded.

## Protocol references

This Rust implementation is licensed under GPL-3.0-or-later. See LICENSE.
It draws on the following projects for the lighting protocol and hardware details.

- [tr1xem/AWCC](https://github.com/tr1xem/AWCC/blob/b987984fcf1937463f8e0a6618b66f56f0f0812a/Hacking_LIGHT.md) documents the zone and action packet format.
- [JakeLaney/alien-lights](https://github.com/JakeLaney/alien-lights/blob/30121006e75ee2ad54d60c972b9f0a61b6d799c8/alien-lights) describes live playback, dimming and timing.
- [bhoult/alienware-aurora-lighting](https://github.com/bhoult/alienware-aurora-lighting/blob/3e10987ac93d9d4e8f5b6765826ad72c6a2da964/README.md) documents the play result and Linux device permissions for a newer Aurora.
- [tr1xem/alienfx-linux](https://github.com/tr1xem/alienfx-linux/blob/a16a4164d98d948cd294f3164fa5862cf08f8d12/AlienFX-SDK/include/alienfx_control.h) describes the v4 controller commands.
