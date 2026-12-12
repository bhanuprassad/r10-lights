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
const ZONES: [u8; 4] = [0, 1, 2, 3];
const START: &[u8] = &[3, 0x21, 0, 1, 0xff, 0xff];
const PLAY: &[u8] = &[3, 0x21, 0, 3, 0xff, 0xff];

pub struct Controller {
    file: File,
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
    let stable = match command[1] {
        0x20 | 0x26 => 3,
        0x21 => 4,
        _ => 2,
    };
    if command == PLAY && reply.get(6) == Some(&0xff) {
        return Err("The controller rejected this lighting pattern (0xFF).".into());
    }
    if reply.len() < 7 || !reply.starts_with(&command[..stable]) {
        return Err(format!(
            "Unexpected response to {command:02x?}: {reply:02x?}"
        ));
    }
    Ok(())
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
        file.try_lock()
            .map_err(|e| format!("Cannot lock the LED controller: {e}"))?;
        // Recheck on the open file in case the hidraw number changed.
        let mut identity = [0; 8];
        transfer(&file, 0x80004803, &mut identity)?;
        if identity != [3, 0, 0, 0, 0x7c, 0x18, 0x50, 5] {
            return Err("USB identity changed. Retry.".into());
        }
        let mut dev = Self {
            file,
            description: String::new(),
        };
        let config = dev.send(&[3, 0x20, 2])?;
        check_config(&config)?;
        let fw = dev.send(&[3, 0x20, 0])?;
        dev.description = format!(
            "AW-ELC 187c:0550 · {} · platform 0809 · 4 zones · firmware {}.{}.{}",
            path.display(),
            fw[3],
            fw[4],
            fw[5]
        );
        Ok(dev)
    }

    fn send(&self, command: &[u8]) -> Result<[u8; 33]> {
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
        if std::env::var_os("R10_TRACE").is_some() {
            eprintln!("{command:02x?} -> {:02x?}", &reply[..10]);
        }
        check_reply(command, &reply)?;
        Ok(reply)
    }

    pub fn apply(&self, scene: &Scene) -> Result<()> {
        for packet in packets(scene)? {
            self.send(&packet)?;
        }
        Ok(())
    }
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
        for bad in [
            &[3, 33, 0, 3, 255, 255, 255][..],
            &[3, 33, 0, 1, 255, 255, 0],
            &[],
        ] {
            assert!(check_reply(PLAY, bad).is_err())
        }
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
