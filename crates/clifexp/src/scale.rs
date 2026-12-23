pub const SCALE_ENV: &str = "WINIT_X11_SCALE_FACTOR";
const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 4.0;
const BASE_DPI: f64 = 96.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct XSettings {
    pub window_scale: Option<i32>,
    pub xft_dpi: Option<f64>,
    pub unscaled_dpi: Option<f64>,
}

#[must_use]
pub fn parse_xsettings(data: &[u8]) -> XSettings {
    let mut settings = XSettings::default();
    let Some(&order) = data.first() else {
        return settings;
    };
    let reader = Reader {
        data,
        big_endian: order == 1,
    };
    let Some(count) = reader.u32(8) else {
        return settings;
    };
    let mut pos = 12;
    for _ in 0..count {
        let (Some(kind), Some(name_len)) = (data.get(pos).copied(), reader.u16(pos + 2)) else {
            break;
        };
        let name_start = pos + 4;
        let name_end = name_start + usize::from(name_len);
        let Some(name) = data.get(name_start..name_end) else {
            break;
        };
        let value = name_end.next_multiple_of(4) + 4;
        let next = match kind {
            0 => {
                let Some(int) = reader.i32(value) else {
                    break;
                };
                match name {
                    b"Gdk/WindowScalingFactor" => settings.window_scale = Some(int),
                    b"Xft/DPI" => settings.xft_dpi = Some(f64::from(int) / 1024.0),
                    b"Gdk/UnscaledDPI" => settings.unscaled_dpi = Some(f64::from(int) / 1024.0),
                    _ => {}
                }
                value + 4
            }
            1 => {
                let Some(len) = reader.u32(value) else {
                    break;
                };
                let Ok(len) = usize::try_from(len) else {
                    break;
                };
                (value + 4 + len).next_multiple_of(4)
            }
            2 => value + 8,
            _ => break,
        };
        pos = next;
    }
    settings
}

struct Reader<'a> {
    data: &'a [u8],
    big_endian: bool,
}

impl Reader<'_> {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.data.get(at..at + N)?.try_into().ok()
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let bytes = self.bytes(at)?;
        Some(if self.big_endian {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let bytes = self.bytes(at)?;
        Some(if self.big_endian {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        })
    }

    fn i32(&self, at: usize) -> Option<i32> {
        let bytes = self.bytes(at)?;
        Some(if self.big_endian {
            i32::from_be_bytes(bytes)
        } else {
            i32::from_le_bytes(bytes)
        })
    }
}

#[must_use]
pub fn uses_x11(env: &dyn Fn(&str) -> Option<String>) -> bool {
    let set = |name: &str| env(name).is_some_and(|value| !value.is_empty());
    if !set("DISPLAY") || set(SCALE_ENV) {
        return false;
    }
    !set("WAYLAND_DISPLAY")
        || env("WINIT_UNIX_BACKEND").is_some_and(|value| value.eq_ignore_ascii_case("x11"))
}

#[must_use]
pub fn system_scale(env: &dyn Fn(&str) -> Option<String>, settings: XSettings) -> Option<f64> {
    let window_scale = env("GDK_SCALE")
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|scale| *scale >= 1)
        .or(settings.window_scale.filter(|scale| *scale >= 1))
        .unwrap_or(1);
    let text_scale = env("GDK_DPI_SCALE")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0);
    if window_scale == 1 && (text_scale - 1.0).abs() < f64::EPSILON {
        return None;
    }
    let dpi = settings
        .unscaled_dpi
        .or(settings.xft_dpi)
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .unwrap_or(BASE_DPI);
    let scale = f64::from(window_scale) * dpi / BASE_DPI * text_scale;
    Some(scale.clamp(MIN_SCALE, MAX_SCALE))
}

#[cfg(all(unix, not(target_os = "macos")))]
#[must_use]
pub fn read_xsettings() -> Option<XSettings> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

    let (conn, screen) = x11rb::connect(None).ok()?;
    let selection = conn
        .intern_atom(false, format!("_XSETTINGS_S{screen}").as_bytes())
        .ok()?
        .reply()
        .ok()?
        .atom;
    let property = conn
        .intern_atom(false, b"_XSETTINGS_SETTINGS")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let owner = conn.get_selection_owner(selection).ok()?.reply().ok()?.owner;
    if owner == x11rb::NONE {
        return None;
    }
    let reply = conn
        .get_property(false, owner, property, AtomEnum::ANY, 0, u32::MAX / 4)
        .ok()?
        .reply()
        .ok()?;
    conn.flush().ok()?;
    Some(parse_xsettings(&reply.value))
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
#[must_use]
pub const fn read_xsettings() -> Option<XSettings> {
    None
}

#[must_use]
pub fn detect_x11_scale() -> Option<f64> {
    let env = |name: &str| std::env::var(name).ok();
    if !uses_x11(&env) {
        return None;
    }
    system_scale(&env, read_xsettings()?)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn int(name: &str, value: i32, big: bool) -> Vec<u8> {
        let mut out = vec![0, 0];
        let len = u16::try_from(name.len()).unwrap();
        out.extend(if big { len.to_be_bytes() } else { len.to_le_bytes() });
        out.extend(name.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend([0; 4]);
        out.extend(if big {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        });
        out
    }

    fn string(name: &str, value: &str) -> Vec<u8> {
        let mut out = vec![1, 0];
        out.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
        out.extend(name.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend([0; 4]);
        out.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
        out.extend(value.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
        out
    }

    fn color(name: &str) -> Vec<u8> {
        let mut out = vec![2, 0];
        out.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
        out.extend(name.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend([0; 4]);
        out.extend([0xff; 8]);
        out
    }

    fn blob(big: bool, settings: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![u8::from(big), 0, 0, 0, 0, 0, 0, 1];
        let count = u32::try_from(settings.len()).unwrap();
        out.extend(if big {
            count.to_be_bytes()
        } else {
            count.to_le_bytes()
        });
        for setting in settings {
            out.extend(setting);
        }
        out
    }

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn parses_xfce_settings_skipping_strings_and_colors() {
        let data = blob(
            false,
            &[
                string("Gtk/FontName", "Fira Sans 10"),
                color("Gtk/ColorX"),
                int("Xft/DPI", 86 * 1024, false),
                int("Gdk/WindowScalingFactor", 2, false),
                string("Net/ThemeName", "Adwaita"),
            ],
        );
        assert_eq!(
            parse_xsettings(&data),
            XSettings {
                window_scale: Some(2),
                xft_dpi: Some(86.0),
                unscaled_dpi: None,
            }
        );
    }

    #[test]
    fn parses_big_endian_and_survives_truncation() {
        let data = blob(
            true,
            &[
                int("Gdk/WindowScalingFactor", 3, true),
                int("Gdk/UnscaledDPI", 98_304, true),
            ],
        );
        let parsed = parse_xsettings(&data);
        assert_eq!(parsed.window_scale, Some(3));
        assert_eq!(parsed.unscaled_dpi, Some(96.0));
        for cut in 0..data.len() {
            let _ = parse_xsettings(&data[..cut]);
        }
        assert_eq!(parse_xsettings(&[]), XSettings::default());
    }

    #[test]
    fn scale_follows_gtk_rules() {
        let xfce = XSettings {
            window_scale: Some(2),
            xft_dpi: Some(86.0),
            unscaled_dpi: None,
        };
        let gnome = XSettings {
            window_scale: Some(2),
            xft_dpi: Some(192.0),
            unscaled_dpi: Some(96.0),
        };
        let plain = XSettings {
            window_scale: Some(1),
            xft_dpi: Some(120.0),
            unscaled_dpi: None,
        };
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
        assert!(near(system_scale(&env(&[]), xfce), 2.0 * 86.0 / 96.0));
        assert!(near(system_scale(&env(&[]), gnome), 2.0));
        assert_eq!(system_scale(&env(&[]), plain), None);
        assert_eq!(system_scale(&env(&[("GDK_SCALE", "1")]), xfce), None);
        assert!(near(
            system_scale(&env(&[("GDK_SCALE", "3")]), plain),
            3.0 * 120.0 / 96.0
        ));
        assert!(near(
            system_scale(&env(&[("GDK_DPI_SCALE", "1.5")]), plain),
            1.5 * 120.0 / 96.0
        ));
        assert!(near(
            system_scale(&env(&[("GDK_SCALE", "x")]), xfce),
            2.0 * 86.0 / 96.0
        ));
        assert!(near(system_scale(&env(&[("GDK_SCALE", "9")]), plain), MAX_SCALE));
    }

    #[test]
    fn only_x11_sessions_without_an_explicit_override_are_scaled() {
        assert!(uses_x11(&env(&[("DISPLAY", ":0")])));
        assert!(!uses_x11(&env(&[])));
        assert!(!uses_x11(&env(&[("DISPLAY", ":0"), (SCALE_ENV, "1.5")])));
        assert!(!uses_x11(&env(&[
            ("DISPLAY", ":0"),
            ("WAYLAND_DISPLAY", "wayland-0")
        ])));
        assert!(uses_x11(&env(&[
            ("DISPLAY", ":0"),
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("WINIT_UNIX_BACKEND", "x11"),
        ])));
    }
}
