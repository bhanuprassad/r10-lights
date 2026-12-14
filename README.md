# R10 Lights

Control Alienware Aurora R10 case lighting on Linux with a Rust desktop app and command-line tool. Choose a solid colour, create a breathing effect, cycle through colours or set each controller zone separately.

[Download Linux packages](https://github.com/bhanuprassad/r10-lights/releases/latest) · [Build from source](#build-and-install) · [Command line](#command-line) · [Credits](#credits)

The Rust implementation draws on [AWCC](https://github.com/tr1xem/AWCC) and [alien-lights](https://github.com/JakeLaney/alien-lights). See [credits](#credits) for the protocol references and the parts adapted from each project.

Open **R10 Lights** in your desktop launcher or run `r10-lights`.
Choose a colour and brightness, then click **Apply lighting**. Allow about 2 seconds.
**Lights off** sends zero brightness. Click **Apply lighting** with brightness above zero to turn the lights back on.

![R10 Lights desktop window](preview.png)

## Install a binary package

Download the appropriate x86-64 package from [GitHub Releases](https://github.com/bhanuprassad/r10-lights/releases/latest). These are unsigned packages. Download SHA256SUMS alongside the package and run `sha256sum --ignore-missing -c SHA256SUMS` to check the download. Run the matching command from that directory.

| Distribution | Install version 0.1.1 |
| --- | --- |
| Debian 12+ or Ubuntu 22.04+ | `sudo apt install ./r10-lights_0.1.1-1_amd64.deb` |
| Fedora | `sudo dnf install ./r10-lights-0.1.1-1.x86_64.rpm` |
| Arch Linux or Omarchy | `sudo pacman -U ./r10-lights-0.1.1-1-x86_64.pkg.tar.zst` |

The package contains the desktop launcher, icon and udev rule. Reboot once or run the [device access commands](#device-access) below. Run `r10-lights status` as the logged-in desktop user to verify controller access. A previous installation in `~/.local/bin` may take precedence. Use `/usr/bin/r10-lights` to run the packaged copy directly.

## Hardware and verification

The target is an Alienware Aurora Ryzen Edition R10 on x86-64 Linux with the AW-ELC USB controller `187c:0550`, platform `0809`, and four reported zone IDs. The app checks the USB ID and platform, uses the existing Linux hidraw driver, and locks the controller during each transaction. Close other RGB tools first.

Tested on a Lunar Light R10 running Pop!_OS 24.04 with controller firmware 1.1.6. `r10-lights zone-walk` verified the four zone IDs on this machine:

- **Zone 0 (`0x00`):** Alien head / power button
- **Zone 1 (`0x01`):** Front oval ring
- **Zone 2 (`0x02`):** Unused (no visible LED)
- **Zone 3 (`0x03`):** Side ALIENWARE lettering

The desktop preview maps zone 0 to the power button and zone 1 to the front ring. Run `r10-lights zone-walk` to confirm whether other R10 revisions or firmware versions share the same mapping and report results in [issue #1](https://github.com/bhanuprassad/r10-lights/issues/1). Actual brightness was not measured.

The preview shows the chosen settings. There is no hardware colour readback. The app uses the temporary slot 0xFFFF and never programs startup profiles. Settings may reset after sleep, a restart, or a change in power state. No background service is installed by default. The last colour command acknowledged by the controller is stored in `~/.config/r10-lights/last` (or under XDG_CONFIG_HOME). Switching off or changing brightness alone leaves that file unchanged.

## Command line

Use `r10-lights --version` or `r10-lights -V` to print the installed version without opening the controller.

`r10-lights brightness N` changes only the live brightness (0–100%). It does not overwrite the saved scene. `r10-lights restore` reapplies the saved colours and their original brightness.

```sh
r10-lights status
r10-lights solid A020FF 40
r10-lights brightness 60
r10-lights off
r10-lights restore
r10-lights zone-walk
```

To help verify the R10 zone ID mapping, run `r10-lights zone-walk` (optionally `r10-lights zone-walk RRGGBB LEVEL`). It lights zone IDs 0 through 3 one at a time, asks what lit up for each ID, restores the previously saved scene, and prints a paste-ready Markdown table with controller platform and firmware info for [issue #1](https://github.com/bhanuprassad/r10-lights/issues/1).

To set all four IDs at once, try `r10-lights zones FF0000 00FF00 0000FF FFAA00 40`. This requests red, green, blue and amber for IDs 0 through 3 respectively. Return to purple with `r10-lights solid A020FF 40`. For effects, use `r10-lights breathe 00BBFF 40` or `r10-lights cycle 40`.

## Build and install

Use Git, Rust 1.88 or newer and a Linux desktop with OpenGL. Run these commands as your normal user.

```sh
git clone https://github.com/bhanuprassad/r10-lights.git
cd r10-lights
cargo test --locked
./install-local.sh
```

The script installs a binary in ~/.local/bin, a launcher in ~/.local/share/applications and an SVG icon in ~/.local/share/icons. For a terminal-only build use `cargo build --release --locked --no-default-features` and run `target/release/r10-lights status`.

To build the three distribution packages, install [nFPM](https://github.com/goreleaser/nfpm) (tested with v2.49.2) and binutils. Run `./packaging/build.sh` on x86-64 Linux. The packages and SHA256SUMS appear in `target/packages/v0.1.1/`.

The build checks for a maximum glibc requirement of 2.35. For newer build hosts, set `R10_LIB_DIR` to an absolute directory containing Debian 12 x86-64 `libc.so` and `libm.so` link libraries. The release was linked against those libraries.

## Device access

For source installations only, install the rule with `sudo install -m 0644 70-r10-lights.rules /etc/udev/rules.d/`. Binary packages already include it. To activate the rule without rebooting, run the following commands.

```sh
sudo udevadm control --reload-rules
for d in /sys/class/hidraw/hidraw*; do
    if grep -qx 'HID_ID=0003:0000187C:00000550' "$d/device/uevent"; then
        sudo udevadm trigger --action=change --settle "$d"
    fi
done
r10-lights status
```

If access fails, check your active desktop session and the device ACL. For troubleshooting, `R10_TRACE=1 r10-lights status` prints the configuration and firmware replies. A play response with status 0xFF means the firmware rejected the pattern. The alternative direct colour command 0x27 was rejected on the development machine and is excluded.

## Optional: restore after reboot or sleep

Neither the installer nor the packages enable a background service. These optional systemd files run `r10-lights restore` once per event, using the same temporary lighting slot as the app. No startup profile is written. Apply a colour scene first. A later `off` or `brightness N` command leaves the saved scene intact, so restoring can turn the lights back on.

For v0.1.1 packages, run `cd /usr/share/r10-lights` before following the steps below. The optional files are in `/usr/share/r10-lights/contrib/` and stay inactive until you install them. For source builds, use the repository root instead.

1. **Install the user unit** as your normal desktop user. Both options use it. It looks in `~/.local/bin` before `/usr/bin` and skips restoration if no saved scene exists.

   ```sh
   install -Dm644 contrib/r10-lights-restore.service ~/.config/systemd/user/r10-lights-restore.service
   systemctl --user daemon-reload
   ```

2. **Restore at login** by enabling the unit. It runs when your user manager starts, typically at first login after reboot. To try it immediately, run `systemctl --user start r10-lights-restore.service`.

   ```sh
   systemctl --user enable r10-lights-restore.service
   ```

3. **Restore after sleep** by installing the hook. This works independently of enabling the login option. On resume the hook queues the user unit for the active local X11 or Wayland session on `seat0`. It waits for systemd to finish resuming before contacting that user's manager. Administrator access is needed to install the hook. The app runs as the desktop user with normal udev access.

   ```sh
   sudo install -Dm755 contrib/r10-lights-sleep /usr/lib/systemd/system-sleep/r10-lights
   ```

4. **Disable either option** with the corresponding command. Keep the user unit file while either option is in use.

   ```sh
   # Disable login restore
   systemctl --user disable r10-lights-restore.service
   # Disable resume restore
   sudo rm -f /usr/lib/systemd/system-sleep/r10-lights
   ```

5. **Remove the user unit** once both options are disabled.

   ```sh
   rm -f ~/.config/systemd/user/r10-lights-restore.service
   systemctl --user daemon-reload
   ```

If the lights stay unchanged, check `r10-lights status` and `journalctl --user -u r10-lights-restore.service -b`. The resume hook queues the restore asynchronously and does not wait for the app to finish.

## Uninstall

Disable and remove any optional restore files first. Choose the removal command for your installation.

| Installation | Command |
| --- | --- |
| Debian or Ubuntu | `sudo apt remove r10-lights` |
| Fedora | `sudo dnf remove r10-lights` |
| Arch Linux or Omarchy | `sudo pacman -R r10-lights` |
| Local source install | `./uninstall-local.sh` from the repository root, without sudo |

The local script removes only the binary, desktop launcher and icon. Package managers remove their bundled rule. If you installed a separate rule in `/etc`, remove it when you no longer need controller access. Reload the rules and reboot to clear existing device permissions.

```sh
sudo rm -f /etc/udev/rules.d/70-r10-lights.rules
sudo udevadm control --reload-rules
```

To also delete the saved scene at `~/.config/r10-lights/last` or its XDG equivalent, run

```sh
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/r10-lights/last"
```

## Credits

R10 Lights is a Rust implementation with an egui desktop interface. It uses the following open-source work as references for the AW-ELC protocol and device access. The original projects retain their respective licences. R10 Lights is distributed under [GPL-3.0-or-later](LICENSE).

- [tr1xem/AWCC](https://github.com/tr1xem/AWCC/blob/b987984fcf1937463f8e0a6618b66f56f0f0812a/Hacking_LIGHT.md) provided the packet layout for selecting zones and defining RGB actions.
- [JakeLaney/alien-lights](https://github.com/JakeLaney/alien-lights/blob/30121006e75ee2ad54d60c972b9f0a61b6d799c8/alien-lights) informed the live-slot playback sequence, inverted brightness scale and command delays.
- [bhoult/alienware-aurora-lighting](https://github.com/bhoult/alienware-aurora-lighting/blob/3e10987ac93d9d4e8f5b6765826ad72c6a2da964/README.md) informed the play-result check and the adapted udev rule. Its zone map is for a newer Aurora.
- [tr1xem/alienfx-linux](https://github.com/tr1xem/alienfx-linux/blob/a16a4164d98d948cd294f3164fa5862cf08f8d12/AlienFX-SDK/include/alienfx_control.h) provided a cross-check for the v4 control commands.
- [T-Troll/alienfx-tools](https://github.com/T-Troll/alienfx-tools) supplied the Aurora R12 mapping used as a starting point for the preview.
