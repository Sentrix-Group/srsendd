//! The pictures of the site: logo, parcels, wordmark, bands and icons.

use crate::pixels::{Canvas, Color, hash};

const OUTLINE: Color = "#141414";
/// The parcel outline on a black page, where the dark one would disappear.
const OUTLINE_ON_DARK: Color = "#b9b3a8";
const GOLD: Color = "#d4b483";
const GOLD_LIGHT: Color = "#ecdcc0";
const GOLD_DARK: Color = "#a88a5a";
const GOLD_DEEP: Color = "#8f7448";
const TRAIL: Color = "#e9d8b8";

/// The logo, an arrow pointing right, as `(x, y, colour)` on a 5 by 5 grid.
/// The header, the headline and the favicons all come from this map.
pub const LOGO: [(i32, i32, Color); 9] = [
    (2, 0, GOLD_LIGHT),
    (3, 1, GOLD),
    (0, 2, GOLD_DEEP),
    (1, 2, GOLD),
    (2, 2, GOLD),
    (3, 2, GOLD_LIGHT),
    (4, 2, GOLD),
    (3, 3, GOLD),
    (2, 4, GOLD_DEEP),
];

/// The logo.
pub fn logo() -> Canvas {
    let mut c = Canvas::new(5, 5);
    for (x, y, color) in LOGO {
        c.set(x, y, color);
    }
    c
}

#[derive(Clone, Copy)]
struct Tone {
    top: Color,
    front: Color,
    side: Color,
    tape: Color,
    label: Color,
}

const BROWN: Tone = Tone {
    top: GOLD_LIGHT,
    front: GOLD,
    side: GOLD_DARK,
    tape: "#f6eedf",
    label: GOLD_DEEP,
};
const INK: Tone = Tone {
    top: "#3d3d41",
    front: "#2b2b2e",
    side: "#1e1e20",
    tape: GOLD,
    label: "#4a4a4f",
};
const PALE: Tone = Tone {
    top: "#f6efe2",
    front: "#e8dcc6",
    side: "#c9b796",
    tape: GOLD,
    label: "#b7a27c",
};

/// A parcel seen from above and to the right: a front face of `w` by `h`
/// cells with the top and right faces `d` cells deep, outlined in one cell.
struct Parcel {
    x: i32,
    bottom: i32,
    w: i32,
    h: i32,
    d: i32,
    tone: Tone,
    outline: Color,
    tape: bool,
    label: bool,
}

impl Parcel {
    fn draw(&self, c: &mut Canvas) {
        let Parcel {
            x,
            bottom,
            w,
            h,
            d,
            tone,
            outline,
            ..
        } = *self;
        let edge = bottom - h - 1;
        let right = x + w + 1;
        let tape = x + w / 2;
        c.row(edge - d - 1, x + d + 1, right + d, outline);
        for k in 1..=d {
            let y = edge - k;
            c.set(x + k, y, outline);
            c.row(y, x + k + 1, x + k + w, tone.top);
            c.set(right + k, y, outline);
            if self.tape {
                c.row(y, tape + k, tape + k + 1, tone.tape);
            }
        }
        // The right face rises one cell for every column.
        for k in 1..d {
            for y in edge - k + 1..bottom - k {
                c.set(right + k, y, tone.side);
            }
        }
        for k in 1..=d {
            c.set(right + k, bottom - k, outline);
        }
        for y in edge - d..bottom - d {
            c.set(right + d, y, outline);
        }
        c.row(edge, x, right, outline);
        c.row(bottom, x, right, outline);
        for y in edge + 1..bottom {
            c.set(x, y, outline);
            c.row(y, x + 1, x + w, tone.front);
            c.set(right, y, outline);
            if self.tape {
                c.row(y, tape, tape + 1, tone.tape);
            }
        }
        if self.label {
            c.row(edge + 3, x + 2, x + 4, tone.label);
            c.row(edge + 5, x + 2, x + 5, tone.label);
        }
    }
}

/// `(x, bottom, width, height, depth, tone, label)`.
type Spec = (i32, i32, i32, i32, i32, Tone, bool);

/// The raised row, painted first.
const BACK: [Spec; 7] = [
    (-2, 37, 11, 10, 3, INK, false),
    (33, 37, 18, 9, 2, BROWN, false),
    (69, 37, 18, 10, 2, INK, false),
    (107, 37, 12, 8, 3, BROWN, false),
    (140, 37, 18, 8, 2, INK, false),
    (180, 37, 14, 10, 3, BROWN, false),
    (218, 37, 10, 11, 2, INK, false),
];

const FRONT: [Spec; 14] = [
    (-6, 43, 15, 7, 3, BROWN, false),
    (15, 43, 15, 6, 3, BROWN, false),
    (32, 43, 13, 7, 3, BROWN, true),
    (51, 43, 11, 8, 3, INK, false),
    (68, 43, 13, 7, 3, PALE, true),
    (83, 43, 19, 6, 3, PALE, false),
    (106, 43, 19, 7, 3, INK, true),
    (127, 43, 13, 8, 3, BROWN, true),
    (144, 43, 17, 6, 3, PALE, false),
    (163, 43, 15, 8, 3, BROWN, true),
    (182, 43, 13, 6, 3, BROWN, false),
    (199, 43, 13, 6, 3, INK, false),
    (216, 43, 11, 7, 3, BROWN, false),
    (233, 43, 13, 8, 3, BROWN, true),
];

fn outline(dark: bool) -> Color {
    if dark { OUTLINE_ON_DARK } else { OUTLINE }
}

/// Size of one tile of the parcel strip, in cells of [`STRIP_SCALE`] pixels.
pub const STRIP: (i32, i32) = (240, 44);
/// Pixels per cell of the strip and everything that flies over it.
pub const STRIP_SCALE: i32 = 6;

/// The two rows of parcels on the ground. It repeats sideways.
pub fn ground(dark: bool) -> Canvas {
    let mut c = Canvas::new(STRIP.0, STRIP.1);
    for (x, bottom, w, h, d, tone, label) in BACK.into_iter().chain(FRONT) {
        Parcel {
            x,
            bottom,
            w,
            h,
            d,
            tone,
            outline: outline(dark),
            tape: true,
            label,
        }
        .draw(&mut c);
    }
    c
}

/// A parcel in the air.
pub fn flying_box(dark: bool) -> Canvas {
    let mut c = Canvas::new(8, 7);
    Parcel {
        x: 0,
        bottom: 6,
        w: 5,
        h: 3,
        d: 1,
        tone: BROWN,
        outline: outline(dark),
        tape: false,
        label: false,
    }
    .draw(&mut c);
    c
}

/// The speed lines behind a flying parcel. They end at its left edge.
pub fn trail() -> Canvas {
    let mut c = Canvas::new(14, 7);
    for (y, long) in [(3, false), (5, true)] {
        if long {
            c.row(y, 0, 3, TRAIL);
        }
        c.row(y, 5, 7, TRAIL);
        c.set(8, y, GOLD);
        c.row(y, 10, 12, GOLD);
    }
    c
}

/// The band on top of a card: full at the top, dissolving downwards.
pub fn band() -> Canvas {
    const FILL: [u32; 4] = [100, 50, 26, 8];
    const SHADES: [Color; 4] = [GOLD, GOLD, GOLD_LIGHT, GOLD_DARK];
    const SEED: u32 = 7;
    let mut c = Canvas::new(100, 4);
    for (y, fill) in (0..).zip(FILL) {
        for x in 0..100 {
            let h = hash(x as u32, y as u32, SEED);
            if h % 100 < fill {
                c.set(x, y, SHADES[(h >> 8) as usize % SHADES.len()]);
            }
        }
    }
    c
}

/// A mirrored 5 by 5 pattern, like the one both devices show.
pub fn security_pattern() -> Canvas {
    const SEED: u32 = 21;
    let mut c = Canvas::new(5, 5);
    for y in 0..5 {
        for x in 0..5i32 {
            let half = x.min(4 - x);
            let on = hash(half as u32, y as u32, SEED) & 1 == 1;
            c.set(x, y, if on { OUTLINE } else { GOLD });
        }
    }
    c
}

/// A feature icon from the "why" list.
#[derive(Clone, Copy)]
pub enum Icon {
    /// Encryption.
    Lock,
    /// Short codes.
    Key,
    /// Accept first.
    Check,
    /// Resume.
    Resume,
    /// File names.
    File,
    /// Own relay.
    Server,
}

impl Icon {
    /// The order of the list.
    pub const ALL: [Icon; 6] = [
        Icon::Lock,
        Icon::Key,
        Icon::Check,
        Icon::Resume,
        Icon::File,
        Icon::Server,
    ];

    fn rows(self) -> [&'static str; 7] {
        match self {
            Icon::Lock => [
                "..###..", ".#...#.", ".#...#.", "#######", "###.###", "###.###", "#######",
            ],
            Icon::Key => [
                ".......", "##.....", "#.#####", "##..#.#", ".......", ".......", ".......",
            ],
            Icon::Check => [
                "......#", ".....##", "#...##.", "##.##..", ".###...", "..#....", ".......",
            ],
            Icon::Resume => [
                "..###..", ".#...#.", "#.....#", "#..#..#", "#..##.#", ".#.###.", "..#####",
            ],
            Icon::File => [
                "####...", "#..##..", "#...##.", "#....#.", "#.##.#.", "#....#.", "######.",
            ],
            Icon::Server => [
                "#######", "#.....#", "###.#.#", "#######", "#.....#", "###.#.#", "#######",
            ],
        }
    }

    /// The icon in one colour.
    pub fn canvas(self, color: Color) -> Canvas {
        bitmap(&self.rows(), color)
    }
}

fn bitmap(rows: &[&str], color: Color) -> Canvas {
    let mut c = Canvas::new(rows[0].len() as i32, rows.len() as i32);
    for (y, row) in (0..).zip(rows) {
        for (x, cell) in (0..).zip(row.bytes()) {
            if cell == b'#' {
                c.set(x, y, color);
            }
        }
    }
    c
}

/// "srsendd" in a 5 by 7 pixel font, one column apart.
pub fn wordmark() -> Canvas {
    const S: [&str; 7] = [
        ".....", ".....", ".####", "#....", ".###.", "....#", "####.",
    ];
    const R: [&str; 7] = [
        ".....", ".....", "#.##.", "##..#", "#....", "#....", "#....",
    ];
    const E: [&str; 7] = [
        ".....", ".....", ".###.", "#...#", "#####", "#....", ".###.",
    ];
    const N: [&str; 7] = [
        ".....", ".....", "#.##.", "##..#", "#...#", "#...#", "#...#",
    ];
    const D: [&str; 7] = [
        "....#", "....#", ".##.#", "#..##", "#...#", "#...#", ".####",
    ];
    let mut c = Canvas::new(41, 7);
    for (i, glyph) in (0..).zip([S, R, S, E, N, D, D]) {
        for (y, row) in (0..).zip(glyph) {
            for (x, cell) in (0..).zip(row.bytes()) {
                if cell == b'#' {
                    c.set(i * 6 + x, y, GOLD);
                }
            }
        }
    }
    c
}

/// The picture a link to the web app shows: the logo large over the name, on
/// the dark ground, with nothing small in it, so that it reads as a thumbnail
/// of 150 pixels. 120 by 63 cells of 10 pixels: 1200 by 630.
pub fn app_card() -> Result<Vec<u8>, png::EncodingError> {
    let mut c = Canvas::new(120, 63);
    // The logo, each of its cells 5 by 5 cells, centred above the name.
    for (x, y, color) in LOGO {
        for dy in 0..5 {
            for dx in 0..5 {
                c.set(48 + x * 5 + dx, 8 + y * 5 + dy, color);
            }
        }
    }
    // The name at double size.
    let name = wordmark();
    for y in 0..7 {
        for x in 0..41 {
            if let Some(color) = name.get(x, y) {
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    c.set(19 + x * 2 + dx, 40 + y * 2 + dy, color);
                }
            }
        }
    }
    c.png(10, 0, Some("#0a0a0a"))
}

/// The files of the output that are drawn here: name and bytes.
pub fn files() -> Result<Vec<(&'static str, Vec<u8>)>, png::EncodingError> {
    let logo = logo();
    Ok(vec![
        (
            "ground.svg",
            ground(false).svg_file(STRIP_SCALE).into_bytes(),
        ),
        (
            "ground-dark.svg",
            ground(true).svg_file(STRIP_SCALE).into_bytes(),
        ),
        (
            "box.svg",
            flying_box(false).svg_file(STRIP_SCALE).into_bytes(),
        ),
        (
            "box-dark.svg",
            flying_box(true).svg_file(STRIP_SCALE).into_bytes(),
        ),
        ("trail.svg", trail().svg_file(STRIP_SCALE).into_bytes()),
        ("band.svg", band().svg_file(6).into_bytes()),
        ("favicon.svg", logo.svg_file(6).into_bytes()),
        ("favicon-32.png", logo.png(6, 1, None)?),
        (
            "favicon.ico",
            ico(&[logo.png(6, 1, None)?, logo.png(8, 4, None)?])?,
        ),
        ("favicon-96.png", logo.png(18, 3, None)?),
        // Phones paint a transparent touch icon black, so it gets its own ground.
        ("apple-touch-icon.png", logo.png(28, 20, Some(OUTLINE))?),
        ("og-app.png", app_card()?),
    ])
}

/// An `.ico` file made of PNG images, which every current browser reads. Each
/// image is square and at most 256 pixels wide.
fn ico(images: &[Vec<u8>]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    out.extend([0, 0, 1, 0]);
    out.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for image in images {
        let decoder = png::Decoder::new(std::io::Cursor::new(image));
        let info = decoder
            .read_info()
            .map_err(|_| png::EncodingError::LimitsExceeded)?
            .info()
            .clone();
        // 0 stands for 256.
        let side = |n: u32| if n >= 256 { 0 } else { n as u8 };
        out.extend([side(info.width), side(info.height), 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((image.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for image in images {
        out.extend(image);
    }
    Ok(out)
}
