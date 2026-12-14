// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Effect, Result, Rgb, Scene,
    device::{Controller, DeviceInfo, ZONES},
    hex, parse_level, parse_rgb,
};
use std::{
    fs,
    io::{self, BufRead, Write},
};

const DEFAULT_COLOR: Rgb = [0x00, 0xff, 0xff];
const DEFAULT_LEVEL: u8 = 80;
const ISSUE_URL: &str = "https://github.com/bhanuprassad/r10-lights/issues/1";

fn parse_args(args: &[&str]) -> Result<(Rgb, u8)> {
    let (color, level) = match args {
        [] => (DEFAULT_COLOR, DEFAULT_LEVEL),
        [color] => (parse_rgb(color)?, DEFAULT_LEVEL),
        [color, level] => (parse_rgb(color)?, parse_level(level)?),
        _ => return Err("Usage: r10-lights zone-walk [RRGGBB [1-100]]".into()),
    };
    if level == 0 {
        return Err("Brightness for zone-walk must be 1 to 100.".into());
    }
    Ok((color, level))
}

fn zone_scene(zone_index: usize, color: Rgb, level: u8) -> Scene {
    let colors = std::array::from_fn(|i| if i == zone_index { color } else { [0, 0, 0] });
    Scene {
        effect: Effect::Zones,
        colors,
        level,
    }
}

fn read_system_product() -> Option<String> {
    fs::read_to_string("/sys/class/dmi/id/product_name")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn sanitize_observation(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        "nothing".into()
    } else {
        collapsed.replace('|', "\\|")
    }
}

fn format_report(
    info: &DeviceInfo,
    system: Option<&str>,
    color: Rgb,
    level: u8,
    observations: &[(usize, u8, String)],
) -> String {
    let mut out = String::new();
    out.push_str("### R10 Lights `zone-walk` report\n\n");
    out.push_str("- **Controller:** AW-ELC `187c:0550`\n");
    out.push_str(&format!(
        "- **Platform:** `{}` ({} zones)\n",
        info.platform_hex(),
        info.zones
    ));
    out.push_str(&format!("- **Firmware:** `{}`\n", info.firmware_string()));
    if let Some(model) = system {
        out.push_str(&format!("- **System:** {model}\n"));
    }
    out.push_str(&format!(
        "- **Tool:** `r10-lights {}` (test colour `#{}` at `{level}%`)\n\n",
        env!("CARGO_PKG_VERSION"),
        hex(color)
    ));
    out.push_str("| Zone index | Zone ID | Observed |\n");
    out.push_str("| --- | --- | --- |\n");
    for (index, zone_id, observed) in observations {
        out.push_str(&format!(
            "| {index} | `{zone_id}` (`0x{zone_id:02X}`) | {observed} |\n"
        ));
    }
    out
}

fn load_saved_scene() -> (Option<Scene>, Option<String>) {
    let path = match Scene::path() {
        Ok(p) => p,
        Err(e) => return (None, Some(e)),
    };
    match fs::read_to_string(&path) {
        Ok(text) => match Scene::parse_saved(&text, &path) {
            Ok(scene) => (Some(scene), None),
            Err(e) => (None, Some(e)),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None),
        Err(e) => (
            None,
            Some(format!("Could not read {}: {e}", path.display())),
        ),
    }
}

fn restore_saved<W: Write>(
    saved: Option<Scene>,
    output: &mut W,
    apply: &mut impl FnMut(&Scene) -> Result<()>,
) -> Option<String> {
    let Some(scene) = saved else {
        let _ = writeln!(
            output,
            "\nNo previously saved scene to restore. Run `r10-lights solid A020FF 40` or `r10-lights off` to set your lights."
        );
        return None;
    };
    let _ = writeln!(output, "\nRestoring saved scene ({})…", scene.command());
    let _ = output.flush();
    match apply(&scene) {
        Ok(()) => {
            let _ = writeln!(output, "Restored ‘{}’.", scene.command());
            None
        }
        Err(e) => {
            let _ = writeln!(output, "Warning: could not restore saved scene: {e}");
            Some(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_walk<R: BufRead, W: Write>(
    info: &DeviceInfo,
    system: Option<&str>,
    color: Rgb,
    level: u8,
    saved: Option<Scene>,
    saved_warning: Option<&str>,
    input: &mut R,
    output: &mut W,
    apply: &mut impl FnMut(&Scene) -> Result<()>,
) -> Result<()> {
    let color_hex = hex(color);
    let total = ZONES.len();
    writeln!(output, "{}", info.description()).map_err(|e| e.to_string())?;
    writeln!(
        output,
        "Walking {total} zones one at a time using #{color_hex} at {level}% brightness."
    )
    .map_err(|e| e.to_string())?;
    writeln!(
        output,
        "For each zone, type which LED/area lit up and press Enter (leave blank for \"nothing\")."
    )
    .map_err(|e| e.to_string())?;
    writeln!(output, "Press Ctrl-D to cancel and restore.").map_err(|e| e.to_string())?;
    if let Some(warning) = saved_warning {
        writeln!(output, "Note: {warning}").map_err(|e| e.to_string())?;
    } else if saved.is_none() {
        writeln!(output, "Note: no saved scene found to restore afterwards.")
            .map_err(|e| e.to_string())?;
    }

    let mut observations = Vec::with_capacity(total);
    for (index, &zone_id) in ZONES.iter().enumerate() {
        writeln!(
            output,
            "\n[{}/{}] Zone index {index} | Zone ID {zone_id} (0x{zone_id:02X}) — lighting #{color_hex} at {level}%…",
            index + 1,
            total
        )
        .map_err(|e| e.to_string())?;
        output.flush().map_err(|e| e.to_string())?;

        if let Err(err) = apply(&zone_scene(index, color, level)) {
            let _ = restore_saved(saved, output, apply);
            return Err(err);
        }

        writeln!(
            output,
            "Zone index {index} | Zone ID {zone_id} (0x{zone_id:02X}) is lit."
        )
        .map_err(|e| e.to_string())?;
        write!(output, "What lit up? [nothing]: ").map_err(|e| e.to_string())?;
        output.flush().map_err(|e| e.to_string())?;

        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) => {
                let _ = writeln!(output, "\nCancelled.");
                let _ = restore_saved(saved, output, apply);
                return Err("Zone walk cancelled.".into());
            }
            Ok(_) => {
                observations.push((index, zone_id, sanitize_observation(&line)));
            }
            Err(e) => {
                let _ = restore_saved(saved, output, apply);
                return Err(format!("Failed to read input: {e}"));
            }
        }
    }

    let restore_err = restore_saved(saved, output, apply);
    let report = format_report(info, system, color, level, &observations);
    writeln!(output, "\nPaste the report below into {ISSUE_URL}:\n").map_err(|e| e.to_string())?;
    write!(output, "{report}").map_err(|e| e.to_string())?;
    output.flush().map_err(|e| e.to_string())?;

    if let Some(err) = restore_err {
        return Err(format!(
            "Zone walk completed, but could not restore saved scene: {err}"
        ));
    }
    Ok(())
}

pub fn run(args: &[&str]) -> Result<()> {
    let (color, level) = parse_args(args)?;
    let dev = Controller::open()?;
    let (saved, saved_warning) = load_saved_scene();
    let system = read_system_product();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    run_walk(
        &dev.info,
        system.as_deref(),
        color,
        level,
        saved,
        saved_warning.as_deref(),
        &mut input,
        &mut output,
        &mut |scene| dev.apply(scene),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_info() -> DeviceInfo {
        DeviceInfo {
            path: "/dev/hidraw1".into(),
            platform: [8, 9],
            zones: 4,
            firmware: [1, 1, 6],
        }
    }

    #[test]
    fn parse_args_defaults_and_overrides() {
        assert_eq!(parse_args(&[]).unwrap(), (DEFAULT_COLOR, DEFAULT_LEVEL));
        assert_eq!(
            parse_args(&["#ff0044"]).unwrap(),
            ([0xff, 0x00, 0x44], DEFAULT_LEVEL)
        );
        assert_eq!(
            parse_args(&["00FF88", "55"]).unwrap(),
            ([0x00, 0xff, 0x88], 55)
        );
        assert!(parse_args(&["00FF88", "0"]).is_err());
        assert!(parse_args(&["00FF88", "101"]).is_err());
        assert!(parse_args(&["bad"]).is_err());
        assert!(parse_args(&["00FF88", "50", "extra"]).is_err());
    }

    #[test]
    fn zone_scene_lights_only_selected_zone() {
        for idx in 0..4 {
            let scene = zone_scene(idx, [0xff, 0x10, 0x20], 75);
            assert_eq!(scene.effect, Effect::Zones);
            assert_eq!(scene.level, 75);
            for (z, &rgb) in scene.colors.iter().enumerate() {
                if z == idx {
                    assert_eq!(rgb, [0xff, 0x10, 0x20]);
                } else {
                    assert_eq!(rgb, [0, 0, 0]);
                }
            }
        }
    }

    #[test]
    fn full_walk_prompts_restores_and_outputs_markdown_table() {
        let info = sample_info();
        let saved = Scene::default();
        let mut input = io::Cursor::new("front oval\npower | button\n  side   logo \n\n");
        let mut output = Vec::new();
        let mut applied = Vec::new();

        run_walk(
            &info,
            Some("Alienware Aurora Ryzen Edition"),
            DEFAULT_COLOR,
            DEFAULT_LEVEL,
            Some(saved),
            None,
            &mut input,
            &mut output,
            &mut |scene| {
                applied.push(*scene);
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(applied.len(), 5);
        for (i, scene) in applied.iter().enumerate().take(4) {
            assert_eq!(*scene, zone_scene(i, DEFAULT_COLOR, DEFAULT_LEVEL));
        }
        assert_eq!(applied[4], saved);

        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("Zone index 0 | Zone ID 0 (0x00)"));
        assert!(text.contains("Zone index 3 | Zone ID 3 (0x03)"));
        assert!(text.contains("| 0 | `0` (`0x00`) | front oval |"));
        assert!(text.contains("| 1 | `1` (`0x01`) | power \\| button |"));
        assert!(text.contains("| 2 | `2` (`0x02`) | side logo |"));
        assert!(text.contains("| 3 | `3` (`0x03`) | nothing |"));
        assert!(text.contains("- **Platform:** `0809` (4 zones)"));
        assert!(text.contains("- **Firmware:** `1.1.6`"));
        assert!(text.contains("- **System:** Alienware Aurora Ryzen Edition"));
        assert!(text.contains("Restored ‘solid A020FF 40’."));
    }

    #[test]
    fn cancel_on_eof_still_restores_saved_scene() {
        let info = sample_info();
        let saved = Scene::default();
        let mut input = io::Cursor::new("front oval\n");
        let mut output = Vec::new();
        let mut applied = Vec::new();

        let err = run_walk(
            &info,
            None,
            DEFAULT_COLOR,
            DEFAULT_LEVEL,
            Some(saved),
            None,
            &mut input,
            &mut output,
            &mut |scene| {
                applied.push(*scene);
                Ok(())
            },
        )
        .unwrap_err();

        assert!(err.contains("cancelled"));
        // Zone 0 applied, zone 1 applied (then EOF), then saved scene restored.
        assert_eq!(applied.len(), 3);
        assert_eq!(applied[2], saved);
    }

    #[test]
    fn restore_failure_still_prints_report() {
        let info = sample_info();
        let saved = Scene::default();
        let mut input = io::Cursor::new("a\nb\nc\nd\n");
        let mut output = Vec::new();
        let mut calls = 0;

        let err = run_walk(
            &info,
            None,
            DEFAULT_COLOR,
            DEFAULT_LEVEL,
            Some(saved),
            None,
            &mut input,
            &mut output,
            &mut |_| {
                calls += 1;
                if calls == 5 {
                    Err("busy".into())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();

        assert!(err.contains("busy"));
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("| 0 | `0` (`0x00`) | a |"));
        assert!(text.contains("| 3 | `3` (`0x03`) | d |"));
    }
}
