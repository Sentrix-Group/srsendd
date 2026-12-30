//! The ticket as a QR code in the terminal, two rows of modules to a line.
//!
//! Dark modules on a light ground with a four module quiet zone, so it scans
//! on dark themes too. With colour on, the ground is painted white and the
//! modules black whatever the theme. Without colour, light is the glyph and
//! dark is the terminal's own background, which is the right way round on the
//! dark terminals people mostly have.

use qrcode::{Color, EcLevel, QrCode};

/// Quiet zone, in modules, on every side.
const QUIET: usize = 4;
/// Quiet zone of the smallest code. Phones read it with this much too.
const QUIET_SMALL: usize = 2;

/// The modules of `text` with the quiet zone around them: `true` is dark.
pub fn modules(text: &str) -> Option<Vec<Vec<bool>>> {
    draw(text, EcLevel::M, QUIET)
}

/// The codes for `link`, the easiest to scan first and the smallest last. The
/// smaller ones have the end of the ticket in capitals, which a QR code packs
/// closer. Every version reads a ticket in either case.
pub fn sizes(link: &str) -> impl Iterator<Item = Vec<Vec<bool>>> {
    const BODY: &str = "endpoint";
    let packed = match link.split_once(BODY) {
        Some((head, body)) => format!("{head}{BODY}{}", body.to_ascii_uppercase()),
        None => link.to_string(),
    };
    [
        modules(link),
        draw(&packed, EcLevel::L, QUIET),
        draw(&packed, EcLevel::L, QUIET_SMALL),
    ]
    .into_iter()
    .flatten()
}

fn draw(text: &str, level: EcLevel, quiet: usize) -> Option<Vec<Vec<bool>>> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), level).ok()?;
    let side = code.width();
    let full = side + 2 * quiet;
    let colors = code.to_colors();
    Some(
        (0..full)
            .map(|y| {
                (0..full)
                    .map(|x| {
                        x >= quiet
                            && y >= quiet
                            && x < quiet + side
                            && y < quiet + side
                            && colors[(y - quiet) * side + (x - quiet)] == Color::Dark
                    })
                    .collect()
            })
            .collect(),
    )
}

/// How many terminal columns the code needs.
pub fn columns(text: &str) -> Option<usize> {
    modules(text).map(|m| m.len())
}

/// The lines to print. `colour` paints the ground; otherwise only glyphs are used.
pub fn lines(text: &str, colour: bool) -> Option<Vec<String>> {
    let grid = modules(text)?;
    let side = grid.len();
    let dark = |x: usize, y: usize| y < side && grid[y][x];
    let mut out = Vec::new();
    for y in (0..side).step_by(2) {
        let mut line = String::new();
        for x in 0..side {
            let (top, bottom) = (dark(x, y), dark(x, y + 1));
            if colour {
                let fg = if top { 30 } else { 97 };
                let bg = if bottom { 40 } else { 107 };
                line.push_str(&format!("\x1b[{fg};{bg}m\u{2580}"));
            } else {
                line.push(match (top, bottom) {
                    (false, false) => '\u{2588}',
                    (false, true) => '\u{2580}',
                    (true, false) => '\u{2584}',
                    (true, true) => ' ',
                });
            }
        }
        if colour {
            line.push_str("\x1b[0m");
        }
        out.push(line);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICKET: &str = "srs1endpointaaaabbbbccccddddeeeeffffgggghhhhiiiijjjjkkkkllllmmmmnnnnooooppppqqqqrrrrsssstttt";

    /// Reads the printed lines back into an image of 8 by 8 pixels a module.
    fn picture(lines: &[String]) -> (usize, usize, Vec<u8>) {
        let mut rows: Vec<Vec<(bool, bool)>> = Vec::new(); // (top dark, bottom dark) per cell
        for line in lines {
            let mut cells = Vec::new();
            let (mut fg_dark, mut bg_dark) = (false, false);
            let mut chars = line.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\x1b' {
                    let mut code = String::new();
                    for d in chars.by_ref() {
                        if d == 'm' {
                            break;
                        }
                        code.push(d);
                    }
                    for part in code.trim_start_matches('[').split(';') {
                        match part {
                            "30" => fg_dark = true,
                            "97" => fg_dark = false,
                            "40" => bg_dark = true,
                            "107" => bg_dark = false,
                            _ => {}
                        }
                    }
                    continue;
                }
                cells.push(match c {
                    '\u{2580}' if line.contains('\x1b') => (fg_dark, bg_dark),
                    '\u{2588}' => (false, false),
                    '\u{2580}' => (false, true),
                    '\u{2584}' => (true, false),
                    ' ' => (true, true),
                    other => panic!("unexpected {other:?}"),
                });
            }
            rows.push(cells);
        }
        let width = rows[0].len();
        let height = rows.len() * 2;
        let scale = 8;
        let (w, h) = (width * scale, height * scale);
        let mut pixels = vec![255u8; w * h];
        for (r, cells) in rows.iter().enumerate() {
            for (x, &(top, bottom)) in cells.iter().enumerate() {
                for (dy, dark) in [(0, top), (1, bottom)] {
                    if !dark {
                        continue;
                    }
                    for py in 0..scale {
                        for px in 0..scale {
                            pixels[((r * 2 + dy) * scale + py) * w + x * scale + px] = 0;
                        }
                    }
                }
            }
        }
        (w, h, pixels)
    }

    fn decode(lines: &[String]) -> String {
        let (w, h, pixels) = picture(lines);
        let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| pixels[y * w + x]);
        let grids = image.detect_grids();
        assert_eq!(grids.len(), 1, "one code is found");
        let (_, text) = grids[0].decode().expect("the code decodes");
        text
    }

    #[test]
    fn the_drawn_code_decodes_to_the_ticket_in_colour_and_without() {
        assert_eq!(decode(&lines(TICKET, true).unwrap()), TICKET);
        assert_eq!(decode(&lines(TICKET, false).unwrap()), TICKET);
    }

    #[test]
    fn a_real_length_ticket_decodes_and_fits_eighty_columns() {
        let long = format!("srs1{}", "abcdefghij".repeat(20));
        assert_eq!(long.len(), 204);
        assert_eq!(decode(&lines(&long, true).unwrap()), long);
        assert!(columns(&long).unwrap() <= 80);
    }

    #[test]
    fn there_is_a_light_quiet_zone_all_round() {
        let grid = modules(TICKET).unwrap();
        let n = grid.len();
        for i in 0..n {
            for q in 0..QUIET {
                assert!(!grid[q][i] && !grid[n - 1 - q][i] && !grid[i][q] && !grid[i][n - 1 - q]);
            }
        }
    }

    #[test]
    fn colour_paints_the_ground_and_plain_uses_only_glyphs() {
        let coloured = lines(TICKET, true).unwrap();
        assert!(coloured[0].starts_with("\x1b[97;107m"));
        assert!(
            lines(TICKET, false)
                .unwrap()
                .iter()
                .all(|l| !l.contains('\x1b'))
        );
    }

    /// The Android app's scanner decodes this very file (QrCodeFixtureTest), so
    /// what the terminal prints is what the app is known to read.
    #[test]
    fn the_fixture_the_app_scanner_reads_is_what_the_terminal_prints() {
        // Made up: a key of counting bytes and documentation addresses.
        let ticket = srsendd_proto::ticket::encode(&srsendd_proto::ticket::Address {
            id: core::array::from_fn(|i| i as u8),
            addrs: vec![
                "192.0.2.10:51000".parse().unwrap(),
                "198.51.100.7:51000".parse().unwrap(),
            ],
            relays: srsendd_proto::ticket::DEFAULT_RELAYS
                .iter()
                .map(|r| r.to_string())
                .collect(),
        });
        let text = lines(&ticket, false).unwrap().join("\n") + "\n";
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let (picture, words) = (dir.join("qr-ticket.txt"), dir.join("qr-ticket.ticket"));
        if std::env::var_os("SRSENDD_UPDATE_FIXTURE").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&picture, &text).unwrap();
            std::fs::write(&words, format!("{ticket}\n")).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&picture).unwrap(),
            text,
            "run with SRSENDD_UPDATE_FIXTURE=1"
        );
        assert_eq!(
            std::fs::read_to_string(&words).unwrap().trim(),
            ticket,
            "run with SRSENDD_UPDATE_FIXTURE=1"
        );
        assert!(ticket.len() < 100, "{}", ticket.len());
        assert_eq!(decode(&lines(&ticket, false).unwrap()), ticket);
    }
}
