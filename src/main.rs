// SPDX-License-Identifier: GPL-3.0-or-later
mod device;
#[cfg(feature = "gui")]
mod gui;
use device::Controller;
use std::{env, fs, path::PathBuf};
type Result<T> = std::result::Result<T, String>;
type Rgb = [u8; 3];
const CYCLE: [Rgb; 3] = [[0xff, 0x16, 0x64], [0x65, 0x24, 0xff], [0, 0xef, 0xc2]];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    Solid,
    Breathe,
    Cycle,
    Zones,
    Dim,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Scene {
    effect: Effect,
    colors: [Rgb; 4],
    level: u8,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            effect: Effect::Solid,
            colors: [[160, 32, 255]; 4],
            level: 40,
        }
    }
}
const HELP: &str = "R10 Lights · Linux · AW-ELC 0809
  r10-lights                         Open the desktop controls (GUI build)
  r10-lights --version, -V           Print the version
  r10-lights status                  Query controller, leave lighting unchanged
  r10-lights solid A020FF 40         Set all zones to purple at 40%
  r10-lights zones FF0044 0088FF 00FF99 FFCC00 50
  r10-lights breathe 0088FF 40       Fade in and out
  r10-lights cycle 40                Rotate three colours
  r10-lights brightness 60           Adjust brightness only
  r10-lights off                     Set brightness to 0%
  r10-lights restore                 Reapply the last colour scene
Use RRGGBB hex and 0–100 percent. Changes use the live slot only.";

fn parse_rgb(s: &str) -> Result<Rgb> {
    let t = s.strip_prefix('#').unwrap_or(s);
    if t.len() != 6 || !t.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Expected RRGGBB, got {s}"));
    }
    let [_, r, g, b] = u32::from_str_radix(t, 16).unwrap().to_be_bytes();
    Ok([r, g, b])
}
fn hex([r, g, b]: Rgb) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

impl Scene {
    fn parse(args: &[&str]) -> Result<Self> {
        let mut s = Self::default();
        let (effect, level) = match args {
            ["solid" | "breathe", color, p] => {
                s.colors = [parse_rgb(color)?; 4];
                (
                    if args[0] == "solid" {
                        Effect::Solid
                    } else {
                        Effect::Breathe
                    },
                    *p,
                )
            }
            ["zones", a, b, c, d, p] => {
                s.colors = [parse_rgb(a)?, parse_rgb(b)?, parse_rgb(c)?, parse_rgb(d)?];
                (Effect::Zones, *p)
            }
            ["cycle", p] => (Effect::Cycle, *p),
            ["brightness", p] => (Effect::Dim, *p),
            ["off"] => (Effect::Dim, "0"),
            _ => return Err(HELP.into()),
        };
        s.effect = effect;
        s.level = level
            .parse::<u8>()
            .ok()
            .filter(|n| *n <= 100)
            .ok_or("Brightness must be 0 to 100.")?;
        Ok(s)
    }
    fn command(&self) -> String {
        let c = hex(self.colors[0]);
        let cmd = match self.effect {
            Effect::Solid => format!("solid {c}"),
            Effect::Breathe => format!("breathe {c}"),
            Effect::Zones => format!("zones {}", self.colors.map(hex).join(" ")),
            Effect::Cycle => "cycle".into(),
            Effect::Dim => "brightness".into(),
        };
        format!("{cmd} {}", self.level)
    }
    fn path() -> Result<PathBuf> {
        let dir = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|s| PathBuf::from(s).join(".config")))
            .ok_or("Missing home directory")?;
        Ok(dir.join("r10-lights/last"))
    }
    fn load() -> Result<Self> {
        let text = fs::read_to_string(Self::path()?).map_err(|e| format!("No saved scene: {e}"))?;
        Self::parse(&text.split_whitespace().collect::<Vec<_>>())
    }
    fn save(&self) -> Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, self.command())
            .and_then(|_| fs::rename(tmp, path))
            .map_err(|e| e.to_string())
    }
    fn run(self) -> Result<String> {
        let dev = Controller::open()?;
        dev.apply(&self)?;
        let mut msg = format!("Controller replied to ‘{}’.", self.command());
        if self.effect != Effect::Dim
            && let Err(e) = self.save()
        {
            msg.push_str(&format!(" Could not save scene: {e}"));
        }
        Ok(msg)
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        #[cfg(feature = "gui")]
        [] | ["gui"] => return gui::run(),
        #[cfg(not(feature = "gui"))]
        [] => println!("{HELP}"),
        ["help" | "--help" | "-h"] => println!("{HELP}"),
        ["--version" | "-V"] => println!("r10-lights {}", env!("CARGO_PKG_VERSION")),
        ["status"] => println!("{}", Controller::open()?.description),
        ["restore"] => println!("{}", Scene::load()?.run()?),
        _ => println!("{}", Scene::parse(&args)?.run()?),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid() {
        for args in [
            "solid 123456 101",
            "solid ééé 0",
            "zones 123456 50",
            "off extra",
            "brightness -2",
            "solid +12345 40",
            "restore",
        ] {
            assert!(Scene::parse(&args.split_whitespace().collect::<Vec<_>>()).is_err())
        }
    }
    #[test]
    fn roundtrip() {
        for args in [
            "solid #Aa0011 0",
            "zones 112233 334455 665544 ABCDEF 99",
            "breathe 123456 20",
            "cycle 100",
            "off",
        ] {
            let s = Scene::parse(&args.split_whitespace().collect::<Vec<_>>()).unwrap();
            assert_eq!(
                Scene::parse(&s.command().split_whitespace().collect::<Vec<_>>()).unwrap(),
                s
            );
        }
    }
}
