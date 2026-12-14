// SPDX-License-Identifier: GPL-3.0-or-later
//! AW-ELC live lighting. See README for protocol sources and hardware scope.
use crate::{Effect, Result, Scene};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::fd::AsRawFd,
    time::Duration,
};

const ID: &str = "HID_ID=0003:0000187C:00000550";
pub const ZONES: [u8; 4] = [0, 1, 2, 3];
const START: &[u8] = &[3, 0x21, 0, 1, 0xff, 0xff];
const PLAY: &[u8] = &[3, 0x21, 0, 3, 0xff, 0xff];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub path: String,
    pub platform: [u8; 2],
    pub zones: u8,
    pub firmware: [u8; 3],
}

impl DeviceInfo {
    pub fn platform_hex(&self) -> String {
        format!("{:02x}{:02x}", self.platform[0], self.platform[1])
    }

    pub fn firmware_string(&self) -> String {
        format!(
            "{}.{}.{}",
            self.firmware[0], self.firmware[1], self.firmware[2]
        )
    }

    pub fn description(&self) -> String {
        format!(
            "AW-ELC 187c:0550 · {} · platform {} · {} zones · firmware {}",
            self.path,
            self.platform_hex(),
            self.zones,
            self.firmware_string()
        )
    }
}

pub struct Controller {
    file: File,
    pub info: DeviceInfo,
    pub description: String,
}

// Linux x86_64 <linux/hidraw.h>. The unnumbered 33-byte report has a zero
// report ID in front for HIDIOCSOUTPUT and HIDIOCGINPUT.
fn transfer<const N: usize>(file: &File, op: libc::c_ulong, data: &mut [u8; N]) -> Result<usize> {
    let request = op | ((N as libc::c_ulong) << 16);
    // SAFETY: ioctl gets a live descriptor and a writable buffer of exactly
    // the encoded size. The only requests used here are fixed hidraw ioctls.
    let n = unsafe { libc::ioctl(file.as_raw_fd(), request, data.as_mut_ptr()) };
    if n < 0 {
        return Err(format!(
            "hidraw ioctl {request:#x} failed: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(n as usize)
}

fn check_config(reply: &[u8]) -> Result<()> {
    if !reply.starts_with(&[3, 0x20, 2, 8, 9, 4]) {
        return Err(format!(
            "Expected AW-ELC platform 0809 with four zones, got {reply:02x?}"
        ));
    }
    Ok(())
}

fn check_reply(command: &[u8], reply: &[u8]) -> Result<()> {
    let Some(&cmd) = command.get(1) else {
        return Err(format!(
            "Unexpected response to {command:02x?}: {reply:02x?}"
        ));
    };
    let stable = match cmd {
        0x20 | 0x26 => 3,
        0x21 => 4,
        _ => 2,
    };
    if command.len() < stable || reply.len() < 7 || !reply.starts_with(&command[..stable]) {
        return Err(format!(
            "Unexpected response to {command:02x?}: {reply:02x?}"
        ));
    }
    if command == PLAY && reply[6] == 0xff {
        return Err("The controller rejected this lighting pattern (0xFF).".into());
    }
    Ok(())
}

// File::try_lock is only available from Rust 1.89. Use the same Linux
// nonblocking exclusive lock on 1.88. Closing the file releases it.
fn try_lock(file: &File) -> Result<()> {
    loop {
        // SAFETY: the borrowed file owns the descriptor throughout the call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        return if err.kind() == io::ErrorKind::WouldBlock {
            Err("Another r10-lights or RGB tool is currently using the LED controller.".into())
        } else {
            Err(format!("Cannot lock the LED controller: {err}"))
        };
    }
}

fn trace_enabled(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

impl Controller {
    pub fn open() -> Result<Self> {
        let devices =
            fs::read_dir("/sys/class/hidraw").map_err(|e| format!("Cannot scan hidraw: {e}"))?;
        let mut matches = devices.flatten().filter(|d| {
            fs::read_to_string(d.path().join("device/uevent"))
                .is_ok_and(|s| s.lines().any(|l| l == ID))
        });
        let device = matches
            .next()
            .ok_or("Alienware AW-ELC 187c:0550 was not found.")?;
        if matches.next().is_some() {
            return Err("Multiple AW-ELC controllers detected.".into());
        }
        let path = std::path::Path::new("/dev").join(device.file_name());
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}. Check the udev rule in README.md.", path.display()))?;
        try_lock(&file)?;
        // Recheck on the open file in case the hidraw number changed.
        let mut identity = [0; 8];
        transfer(&file, 0x80004803, &mut identity)?;
        if identity != [3, 0, 0, 0, 0x7c, 0x18, 0x50, 5] {
            return Err("USB identity changed. Retry.".into());
        }
        let mut dev = Self {
            file,
            info: DeviceInfo {
                path: path.display().to_string(),
                platform: [0; 2],
                zones: 0,
                firmware: [0; 3],
            },
            description: String::new(),
        };
        let config = dev.send(&[3, 0x20, 2])?;
        check_config(&config)?;
        let fw = dev.send(&[3, 0x20, 0])?;
        dev.info.platform = [config[3], config[4]];
        dev.info.zones = config[5];
        dev.info.firmware = [fw[3], fw[4], fw[5]];
        dev.description = dev.info.description();
        Ok(dev)
    }

    fn send(&self, command: &[u8]) -> Result<[u8; 33]> {
        if !(2..=33).contains(&command.len()) {
            return Err(format!(
                "Invalid HID command length {} (expected 2–33 bytes)",
                command.len()
            ));
        }
        let mut output = [0; 34];
        output[1..=command.len()].copy_from_slice(command);
        if transfer(&self.file, 0xc000480b, &mut output)? != 34 {
            return Err("Short HID output report".into());
        }
        std::thread::sleep(Duration::from_millis(if command == PLAY {
            1000
        } else {
            80
        }));
        let mut input = [0; 34];
        let n = transfer(&self.file, 0xc000480a, &mut input)?;
        if n != 34 || input[0] != 0 {
            return Err(format!("Invalid HID input ({n} bytes): {input:02x?}"));
        }
        let reply: [u8; 33] = input[1..].try_into().unwrap();
        if trace_enabled(std::env::var_os("R10_TRACE").as_deref()) {
            eprintln!("{command:02x?} -> {:02x?}", &reply[..10]);
        }
        check_reply(command, &reply)?;
        Ok(reply)
    }

    pub fn apply(&self, scene: &Scene) -> Result<()> {
        apply_packets(scene, |packet| self.send(packet).map(|_| ()))
    }
}

fn apply_packets(scene: &Scene, mut send: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    let mut started = false;
    for packet in packets(scene)? {
        // Even a failed START reply may mean the controller received START.
        started |= packet == START;
        if let Err(error) = send(&packet) {
            if started {
                return Err(format!(
                    "{error} Lighting update incomplete. Retry Apply lighting or run `r10-lights {}`.",
                    scene.command()
                ));
            }
            return Err(error);
        }
    }
    Ok(())
}

fn packets(scene: &Scene) -> Result<Vec<Vec<u8>>> {
    if scene.level > 100 {
        return Err("Brightness must be 0 to 100.".into());
    }
    let mut out = vec![];
    if scene.effect != Effect::Dim {
        out.push(START.to_vec());
        let groups = if scene.effect == Effect::Zones { 4 } else { 1 };
        for i in 0..groups {
            let zones = if groups == 1 {
                &ZONES[..]
            } else {
                &ZONES[i..i + 1]
            };
            let mut select = vec![3, 0x23, 1, 0, zones.len() as u8];
            select.extend_from_slice(zones);
            out.push(select);
            let mut action = vec![3, 0x24];
            let color = scene.colors[i];
            let steps = match scene.effect {
                Effect::Breathe => vec![color, [0; 3]],
                Effect::Cycle => crate::CYCLE.to_vec(),
                _ => vec![color],
            };
            let timing = if steps.len() == 1 {
                [0, 7, 0xd0, 0, 0xfa]
            } else {
                [2, 7, 0xd0, 0, 100]
            };
            for rgb in steps {
                action.extend(timing);
                action.extend(rgb);
            }
            out.push(action);
        }
        out.push(PLAY.to_vec());
    }
    let mut dim = vec![3, 0x26, 100 - scene.level, 0, 4];
    dim.extend(ZONES);
    out.push(dim);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_lengths_before_ioctl() {
        let dev = Controller {
            file: File::open("/dev/null").unwrap(),
            info: DeviceInfo {
                path: "/dev/null".into(),
                platform: [8, 9],
                zones: 4,
                firmware: [1, 1, 6],
            },
            description: String::new(),
        };
        for n in [0, 1, 34, 128] {
            assert!(
                dev.send(&vec![0; n])
                    .unwrap_err()
                    .contains("command length")
            );
        }
    }

    #[test]
    fn lock_contention_is_actionable() {
        let path = std::env::temp_dir().join(format!("r10-lock-{}", std::process::id()));
        let owner = File::create_new(&path).unwrap();
        let other = File::open(&path).unwrap();
        fs::remove_file(path).unwrap();
        try_lock(&owner).unwrap();
        assert!(try_lock(&other).unwrap_err().contains("currently using"));
        drop(owner);
        try_lock(&other).unwrap();
    }

    #[test]
    fn interrupted_scene_stops_and_suggests_exact_retry() {
        let scene = Scene::default();
        for fail_at in 1..=packets(&scene).unwrap().len() {
            let mut calls = 0;
            let err = apply_packets(&scene, |_| {
                calls += 1;
                if calls == fail_at {
                    Err("short write".into())
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
            assert_eq!(calls, fail_at);
            assert!(err.contains("short write") && err.contains("r10-lights solid A020FF 40"));
        }
        let off = Scene::parse(&["off"]).unwrap();
        assert_eq!(
            apply_packets(&off, |_| Err("busy".into())).unwrap_err(),
            "busy"
        );
    }

    #[test]
    fn scope() {
        assert!(check_config(&[3, 32, 2, 8, 9, 4]).is_ok());
        for bad in [
            [3, 32, 2, 8, 17, 70],
            [3, 32, 2, 8, 9, 3],
            [3, 32, 0, 8, 9, 4],
        ] {
            assert!(check_config(&bad).is_err())
        }
    }
    #[test]
    fn errors() {
        assert!(check_reply(PLAY, &[3, 33, 0, 3, 255, 255, 0]).is_ok());
        assert!(
            check_reply(PLAY, &[3, 33, 0, 3, 255, 255, 255])
                .unwrap_err()
                .contains("0xFF")
        );
        // Header mismatch must report unexpected response even when byte 6 is 0xFF.
        assert!(
            check_reply(PLAY, &[0, 0, 0, 0, 0, 0, 255])
                .unwrap_err()
                .contains("Unexpected response")
        );
        assert!(check_reply(&[], &[3, 33, 0, 3, 255, 255, 0]).is_err());
        assert!(check_reply(&[3], &[3, 33, 0, 3, 255, 255, 0]).is_err());
        for bad in [&[3, 33, 0, 1, 255, 255, 0][..], &[]] {
            assert!(check_reply(PLAY, bad).is_err())
        }
    }

    #[test]
    fn trace_env_parsing() {
        use std::ffi::OsStr;
        assert!(!trace_enabled(None));
        assert!(!trace_enabled(Some(OsStr::new(""))));
        assert!(!trace_enabled(Some(OsStr::new("0"))));
        assert!(trace_enabled(Some(OsStr::new("1"))));
    }
    #[test]
    fn purple() {
        let p = packets(&Scene::default()).unwrap();
        assert_eq!(
            p,
            vec![
                START.to_vec(),
                vec![3, 35, 1, 0, 4, 0, 1, 2, 3],
                vec![3, 36, 0, 7, 208, 0, 250, 160, 32, 255],
                PLAY.to_vec(),
                vec![3, 38, 60, 0, 4, 0, 1, 2, 3]
            ]
        );
    }
    #[test]
    fn distinct_colors() {
        let scene = Scene::parse(&["zones", "012345", "6789ab", "cdef01", "234567", "90"]).unwrap();
        let p = packets(&scene).unwrap();
        for i in 0..4 {
            assert_eq!(&p[2 * i + 2][7..], &scene.colors[i]);
        }
    }
    #[test]
    fn levels_and_effects() {
        let encode = |args: &[&str]| packets(&Scene::parse(args).unwrap()).unwrap();
        assert_eq!(encode(&["off"]), vec![vec![3, 38, 100, 0, 4, 0, 1, 2, 3]]);
        assert_eq!(encode(&["brightness", "100"])[0][2], 0);
        assert_eq!(encode(&["cycle", "40"])[2].len(), 26);
        let b = encode(&["breathe", "abcdef", "30"]);
        assert_eq!(b[2].len(), 18);
        assert_eq!(&b[2][15..], &[0, 0, 0]);
    }
    #[test]
    fn live_only() {
        for effect in [
            Effect::Solid,
            Effect::Zones,
            Effect::Breathe,
            Effect::Cycle,
            Effect::Dim,
        ] {
            let p = packets(&Scene {
                effect,
                ..Scene::default()
            })
            .unwrap();
            assert!(p.iter().all(|v| v.len() <= 33
                && match v[1] {
                    0x21 => v == START || v == PLAY,
                    0x23 | 0x24 | 0x26 => true,
                    _ => false,
                }));
            if effect == Effect::Zones {
                for i in 0..4 {
                    assert_eq!(p[2 * i + 1], [3, 35, 1, 0, 1, i as u8]);
                }
            }
            if effect == Effect::Dim {
                assert_eq!(p.len(), 1);
            }
        }
    }
}
