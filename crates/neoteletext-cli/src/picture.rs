//! ReGIS and NAPLPS pictures for `neottx render`, `show`, `view` and
//! `check` (renderer parity PAR-7, REQ-6763 item 1): drawn as the browser
//! draws them, with the project's own renderers, the provided character
//! sets from the compiled Noto Teletext glyphs (PAR-12, REQ-6668) and the
//! joining data of the plain Arabic-script sets (PAR-3).
//!
//! A picture of either language is 960 by 540 pixels in its colour map: a
//! ReGIS page's screen (DEC-7789) and a NAPLPS page's own raster with
//! square units (DEC-7715; DEC-7716 items 1 and 2). `show` and `view` lay
//! it out with its teletext page's row 0 above and row 24 below when the
//! page shows prompts, each 20 lines at the picture's width (layout H2,
//! DEC-7716 item 9, DEC-7792 item 10).

use neoteletext_core::charset::CharRef;
use neoteletext_core::consts::{CELL_HEIGHT, CELL_WIDTH};
use neoteletext_core::glyphs::conformance::{FONT_SET_COUNT, FONT_SETS};
use neoteletext_core::glyphs::{GlyphSet, JOINED_SETS, JoiningClass, joining};
use neoteletext_image::palette::Rgba;
use neoteletext_image::raster::Raster;

/// The renderers' sets are the engine's (PAR-12).
const _: () = assert!(regis::limits::PROVIDED_SETS as usize == FONT_SET_COUNT);
const _: () = assert!(naplps::TELETEXT_SET_COUNT == FONT_SET_COUNT);

/// The first and last code of a provided set.
const FIRST_CODE: u8 = 0x20;
const LAST_CODE: u8 = 0x7F;
/// A picture's width and height: the ReGIS renderer's screen (DEC-7789)
/// and the NAPLPS renderer's raster (DEC-7716 item 1), which are the same.
pub const PICTURE_WIDTH: usize = regis::SCREEN_WIDTH as usize;
/// See [`PICTURE_WIDTH`].
pub const PICTURE_HEIGHT: usize = regis::SCREEN_HEIGHT as usize;
const _: () = assert!(
    naplps::limits::RASTER_WIDTH as usize == PICTURE_WIDTH
        && naplps::limits::RASTER_HEIGHT as usize == PICTURE_HEIGHT
        && naplps::limits::RECEIVER_CANVAS_WIDTH == naplps::limits::RASTER_WIDTH
        && naplps::limits::RECEIVER_CANVAS_HEIGHT == naplps::limits::RASTER_HEIGHT,
    "a ReGIS screen and a NAPLPS raster are both 960 by 540 (DEC-7789)"
);
// The records' bounds are the renderers' (DEC-7716 item 7): the web crate,
// which has no renderer, states them.
const _: () = assert!(
    neoteletext_web::records::naplps_objects::RASTER_WIDTH as u32 == naplps::limits::RASTER_WIDTH
        && neoteletext_web::records::naplps_objects::RASTER_HEIGHT as u32 == naplps::limits::RASTER_HEIGHT
);
// A NAPLPS text cell is the engine's glyph cell, one Noto Teletext glyph a
// cell (DEC-7716 item 4), and a ReGIS text cell is as high (DEC-7792 item
// 9), so the glyphs' lines are the cells'.
const _: () = assert!(
    naplps::limits::CELL_WIDTH as usize == CELL_WIDTH
        && naplps::limits::CELL_HEIGHT as usize == CELL_HEIGHT
        && regis::TEXT_CELL_HEIGHT as usize == CELL_HEIGHT
);
/// The colour map a NeoTeletext receiver gives the NAPLPS renderer: four
/// bits, sixteen entries (the server's and the browser's).
pub(crate) const NAPLPS_PALETTE_BITS: u32 = 4;
/// The device control string that starts ReGIS, for a file of bare
/// commands (the manual's chapter 1).
const REGIS_INTRODUCER: &[u8] = b"\x1bP";

/// A picture language.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    /// ReGIS.
    Regis,
    /// NAPLPS.
    Naplps,
}

/// The picture language of a file, by its name: `.regis`, or `.naplps` and
/// `.nap`.
#[must_use]
pub fn language_of(path: &str) -> Option<Language> {
    let extension = std::path::Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "regis" => Some(Language::Regis),
        "naplps" | "nap" => Some(Language::Naplps),
        _ => None,
    }
}

/// The fonts a picture's own text is drawn in: ReGIS alphabet 0 and the
/// NAPLPS stroke font, from `--regis-font` and `--naplps-font` or else
/// the fonts compiled in.
#[derive(Clone, Debug, Default)]
pub struct Fonts {
    /// The text of a ReGIS font file.
    pub regis: Option<String>,
    /// The text of a NAPLPS stroke font file.
    pub naplps: Option<String>,
}

/// The glyph rows of `code` of set `set`.
fn rows(glyphs: &GlyphSet<'_>, set: u8, code: u8) -> [u16; CELL_HEIGHT] {
    let charset = FONT_SETS.get(usize::from(set)).map_or(FONT_SETS[0].1, |(_, charset)| *charset);
    glyphs.glyph(CharRef::new(charset, code))
}

/// The cell's sides as the renderers take them.
fn cell() -> Result<(u8, u8), String> {
    let width = u8::try_from(CELL_WIDTH).map_err(|_| "the cell is wider than a renderer's glyph".to_owned())?;
    let height = u8::try_from(CELL_HEIGHT).map_err(|_| "the cell is taller than a renderer's glyph".to_owned())?;
    Ok((width, height))
}

/// The 55 provided sets, with joining data, for the ReGIS renderer.
///
/// # Errors
///
/// The renderer's refusal of a set, as text.
pub fn regis_sets() -> Result<Vec<regis::ProvidedSet>, String> {
    let glyphs = GlyphSet::noto_teletext();
    let (width, height) = cell()?;
    let mut sets = Vec::with_capacity(FONT_SET_COUNT);
    for set in 0..u8::try_from(FONT_SET_COUNT).map_err(|_| "too many sets".to_owned())? {
        let mut provided = regis::ProvidedSet::new(width, height).map_err(|error| format!("{error:?}"))?;
        for code in FIRST_CODE..=LAST_CODE {
            provided.set_glyph(code, &rows(&glyphs, set, code)).map_err(|error| format!("{error:?}"))?;
            if !JOINED_SETS.contains(&set) {
                continue;
            }
            let Some(data) = joining(set, code) else { continue };
            let kind = match data.class {
                JoiningClass::None => regis::JoiningType::None,
                JoiningClass::Right => regis::JoiningType::Right,
                JoiningClass::Dual => regis::JoiningType::Dual,
                JoiningClass::Transparent => regis::JoiningType::Transparent,
            };
            provided.set_joining(code, kind).map_err(|error| format!("{error:?}"))?;
            for (form, glyph) in [
                (regis::JoinedForm::Final, &data.final_form),
                (regis::JoinedForm::Initial, &data.initial),
                (regis::JoinedForm::Medial, &data.medial),
            ] {
                provided.set_form(code, form, glyph).map_err(|error| format!("{error:?}"))?;
            }
        }
        sets.push(provided);
    }
    Ok(sets)
}

/// The 55 sets, with joining data, for the NAPLPS renderer.
///
/// # Errors
///
/// The renderer's refusal of a set, as text.
pub fn naplps_sets() -> Result<Vec<naplps::BitmapSet>, String> {
    let glyphs = GlyphSet::noto_teletext();
    let (width, height) = cell()?;
    let mut sets = Vec::with_capacity(FONT_SET_COUNT);
    for set in 0..u8::try_from(FONT_SET_COUNT).map_err(|_| "too many sets".to_owned())? {
        let mut bitmap = naplps::BitmapSet::new(width, height).map_err(|error| format!("{error:?}"))?;
        for code in FIRST_CODE..=LAST_CODE {
            bitmap.set_glyph(code, &rows(&glyphs, set, code)).map_err(|error| format!("{error:?}"))?;
            if !JOINED_SETS.contains(&set) {
                continue;
            }
            let Some(data) = joining(set, code) else { continue };
            let kind = match data.class {
                JoiningClass::None => naplps::JoiningType::None,
                JoiningClass::Right => naplps::JoiningType::Right,
                JoiningClass::Dual => naplps::JoiningType::Dual,
                JoiningClass::Transparent => naplps::JoiningType::Transparent,
            };
            bitmap.set_joining(code, kind).map_err(|error| format!("{error:?}"))?;
            for (form, glyph) in [
                (naplps::JoinForm::Final, &data.final_form),
                (naplps::JoinForm::Initial, &data.initial),
                (naplps::JoinForm::Medial, &data.medial),
            ] {
                bitmap.set_form_glyph(code, form, glyph).map_err(|error| format!("{error:?}"))?;
            }
        }
        sets.push(bitmap);
    }
    Ok(sets)
}

/// A ReGIS terminal with its fonts and the provided sets.
pub(crate) fn regis_terminal(fonts: &Fonts) -> Result<regis::Terminal, String> {
    let mut terminal = regis::Terminal::new();
    let text = fonts.regis.as_deref().unwrap_or(regis_fonts::VT340);
    terminal.set_font(regis::Font::parse(text).map_err(|error| format!("the ReGIS font: {error:?}"))?);
    for (number, set) in (0_u8..).zip(regis_sets()?) {
        terminal.set_provided_set(number, set).map_err(|error| format!("{error:?}"))?;
    }
    Ok(terminal)
}

/// A NAPLPS terminal with its fonts and the 55 sets.
fn naplps_terminal(fonts: &Fonts) -> Result<naplps::Terminal, String> {
    let mut terminal = naplps::Terminal::new(NAPLPS_PALETTE_BITS);
    let text = fonts.naplps.as_deref().unwrap_or(naplps_fonts::NEOTELETEXT);
    terminal.set_font(naplps::StrokeFont::parse(text).map_err(|error| format!("the NAPLPS font: {error:?}"))?);
    for (number, set) in (0_u8..).zip(naplps_sets()?) {
        terminal.set_teletext_set(number, set).map_err(|error| format!("{error:?}"))?;
    }
    Ok(terminal)
}

/// ReGIS bytes as a terminal stream: a file of bare commands is put in a
/// device control string.
fn regis_stream(bytes: &[u8]) -> Vec<u8> {
    if bytes.windows(REGIS_INTRODUCER.len()).any(|window| window == REGIS_INTRODUCER) {
        return bytes.to_vec();
    }
    let mut stream = b"\x1bPp".to_vec();
    stream.extend_from_slice(bytes);
    stream.extend_from_slice(b"\x1b\\");
    stream
}

/// What reading a picture found, for `neottx check` (PAR-7, as the
/// server's checks of PAR-23 report it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Findings {
    /// One line a finding.
    pub lines: Vec<String>,
    /// Whether any is a refusal, which `check` exits non-zero on.
    pub refused: bool,
}

/// Draws `bytes` of `language` as the browser draws them, and what reading
/// them found.
///
/// # Errors
///
/// A font or set the renderer refuses, as text.
pub fn draw(language: Language, bytes: &[u8], fonts: &Fonts) -> Result<(Raster, Findings), String> {
    match language {
        Language::Regis => draw_regis_titled(bytes, fonts).map(|(raster, findings, _)| (raster, findings)),
        Language::Naplps => draw_naplps_with(bytes, fonts, None),
    }
}

fn colour([red, green, blue]: [u8; 3]) -> Rgba {
    Rgba::opaque(red, green, blue)
}

fn draw_regis_titled(bytes: &[u8], fonts: &Fonts) -> Result<(Raster, Findings, Option<String>), String> {
    let mut terminal = regis_terminal(fonts)?;
    let mut screen = regis::Screen::new();
    let mut events = terminal.feed(&mut screen, &regis_stream(bytes));
    events.extend(terminal.finish(&mut screen));
    let mut findings = Findings::default();
    for event in &events {
        match event {
            regis::Event::CommitFailed { error, drawing } => {
                findings.lines.push(format!("a commit failed: code {}, drawing {drawing}", error.code()));
                findings.refused = true;
            }
            regis::Event::LimitReached => {
                findings.lines.push("a work or size limit was reached: some input was not drawn".to_owned());
                findings.refused = true;
            }
            _ => {}
        }
    }
    // Numbered drawings (regis-v2.md) are composed over the screen, as the
    // browser shows them.
    let mut picture = regis::Picture::new();
    terminal.compose(&screen, &mut picture);
    let canvas = if terminal.has_drawings() { picture.canvas() } else { screen.displayed() };
    let mut indices = Vec::new();
    for y in 0..regis::SCREEN_HEIGHT {
        for x in 0..regis::SCREEN_WIDTH {
            indices.push(canvas.pixel(x, y).unwrap_or(0));
        }
    }
    let palette = terminal.palette().colours().iter().copied().map(colour).collect();
    let raster = Raster { width: PICTURE_WIDTH, height: PICTURE_HEIGHT, indices, palette };
    Ok((raster, findings, terminal.title()))
}

fn draw_naplps_with(bytes: &[u8], fonts: &Fonts, objects: Option<&ObjectLayer>) -> Result<(Raster, Findings), String> {
    let mut terminal = naplps_terminal(fonts)?;
    let (width, lines) = (naplps::limits::RECEIVER_CANVAS_WIDTH, naplps::limits::RECEIVER_CANVAS_HEIGHT);
    let view = naplps::UnitScreenView::NEOTELETEXT;
    let mut canvas = naplps::Canvas::new(width, lines, view).map_err(|error| format!("{error:?}"))?;
    terminal.feed(&mut canvas, bytes);
    terminal.finish(&mut canvas);
    let diagnostics = terminal.diagnostics();
    let mut findings = Findings::default();
    for kind in naplps::Refusal::ALL {
        let count = diagnostics.count(kind);
        if count > 0 {
            findings.lines.push(format!("refused: {} ({count})", kind.name()));
            findings.refused = true;
        }
    }
    if let Some(first) = diagnostics.first_refused {
        findings.lines.push(format!("the first refusal is at byte {first}"));
    }
    if diagnostics.passed_over > 0 {
        let first = diagnostics.first_passed_over.unwrap_or(0);
        findings.lines.push(format!("{} bytes passed over, the first at byte {first}", diagnostics.passed_over));
    }
    // The objects are composed over the stream's picture (ANIM-11), as
    // the browser shows them.
    let canvas = match objects {
        Some(objects) => {
            terminal.set_objects(&objects.objects).map_err(|error| format!("the NAPLPS objects: {error:?}"))?;
            let mut presented = naplps::Canvas::new(width, lines, view).map_err(|error| format!("{error:?}"))?;
            terminal.compose(&canvas, &mut presented).map_err(|error| format!("{error:?}"))?;
            // A compose that met the renderer's per-compose work bound
            // (naplps::limits::MAX_COMPOSE_WORK, DEC-6851) shows only the
            // objects it paid for, as the browser does.
            let (spent, stopped) = terminal.compose_work();
            if stopped {
                findings.lines.push(format!("the objects' drawing stopped at the work bound, after {spent} units"));
                findings.refused = true;
            }
            presented
        }
        None => canvas,
    };
    let palette = terminal.palette().colours().iter().copied().map(colour).collect();
    let indices = canvas.pixels().to_vec();
    Ok((Raster { width: PICTURE_WIDTH, height: PICTURE_HEIGHT, indices, palette }, findings))
}

/// The cell grid a page of text is laid out on in a picture (PAR-10,
/// PAR-42): `columns` by `rows`, rows 0 to `rows` − 1, each row 20 lines.
/// The renderers name it: NAPLPS 80 by 27 cells of 12 by 20 (DEC-7716 item
/// 4), ReGIS 60 by 27 cells of 16 by 20 (DEC-7792 item 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextGrid {
    /// The cells across a row.
    pub columns: u32,
    /// The rows.
    pub rows: u32,
}

impl Language {
    /// The cell grid of a page of text in a picture of this language.
    #[must_use]
    pub const fn text_grid(self) -> TextGrid {
        match self {
            Self::Regis => TextGrid { columns: regis::TEXT_COLUMNS, rows: regis::TEXT_ROWS },
            Self::Naplps => TextGrid { columns: naplps::limits::TEXT_COLUMNS, rows: naplps::limits::TEXT_ROWS },
        }
    }
}

/// A ReGIS page's text cell (DEC-7792 item 9): the display cell and the
/// unit cell both the renderer's 16 by 20, `T(S[16,20])T(U[16,20])`, so
/// that a provided glyph of 12 by 20 is scaled into a cell no narrower
/// than it, as DEC-6818 chose 16.
const REGIS_CELL_WIDTH: u32 = regis::TEXT_CELL_WIDTH;
const REGIS_CELL_HEIGHT: u32 = regis::TEXT_CELL_HEIGHT;
/// A unit cell's width is a multiple of the 8-pixel character cell, one
/// between being drawn at "the next smaller size" (the VT330/VT340
/// manual, volume 2, chapter 7, "Unit Cell Size").
const REGIS_UNIT_WIDTH_STEP: u32 = 8;
const _: () = assert!(
    REGIS_CELL_WIDTH.is_multiple_of(REGIS_UNIT_WIDTH_STEP) && REGIS_CELL_WIDTH as usize >= CELL_WIDTH,
    "the unit cell is one the VT340 makes, and no narrower than the glyph"
);
/// The NAPLPS cell (DEC-7716 item 4, RAS-8): one Noto cell, 12 dots by 20
/// lines, row `r` drawn from the foot of its raster lines 20 r to 20 r +
/// 19, the field's origin being its lower left corner.
const NAPLPS_CELL_WIDTH: u32 = naplps::limits::CELL_WIDTH;
const NAPLPS_CELL_HEIGHT: u32 = naplps::limits::CELL_HEIGHT;
/// Multi-value operands are written in six bytes, after DOMAIN selects
/// them (ANSI X3.110-1983 section 5.3.2.2.3, Table 5; RAS-6, DEC-7716 item
/// 6): eighteen bits an axis, a step of 1/131072 of the unit screen, the
/// fewest at which a whole row of 80 characters written as one run from
/// one point keeps every character on its cell (DEC-7716 item 4).
const NAPLPS_OPERAND_BYTES: u8 = 6;
/// TEXT's character field (RAS-8 item 1; DEC-7716 item 4): one cell, 12
/// dots across and 20 lines up of the unit screen's 960 dots (square
/// units), each rounded down to a hair under one cell, 1,638 by 2,730
/// steps, so that the renderer, which covers the pixels whose centres lie
/// inside the field, never covers a thirteenth dot or a twenty-first line.
fn naplps_field() -> (i64, i64) {
    use naplps::{Rounding, unit_steps};
    let screen = i64::from(naplps::limits::RASTER_WIDTH);
    (
        unit_steps(i64::from(NAPLPS_CELL_WIDTH), screen, NAPLPS_OPERAND_BYTES, Rounding::Down),
        unit_steps(i64::from(NAPLPS_CELL_HEIGHT), screen, NAPLPS_OPERAND_BYTES, Rounding::Down),
    )
}
/// SO, SI, RESET clearing the screen to black, TEXT and POINT SET (ABS)
/// (ANSI X3.110-1983 sections 4.3, 5.3.2.1, 5.3.2.3 and 5.3.3.1); a data
/// byte has bit 7 set.
const SHIFT_OUT: u8 = 0x0E;
const SHIFT_IN: u8 = 0x0F;
const NAPLPS_RESET_CLEAR: [u8; 3] = [0x20, 0x48, 0x40];
/// DOMAIN (section 5.3.2.2): its fixed-format byte (Figure 14) gives
/// single-value operands of one byte (b2 b1 zero), multi-value operands of
/// [`NAPLPS_OPERAND_BYTES`] (b5 b4 b3, the length less one) and two
/// dimensions (b6 zero); then the logical pel, (0, 0), in that length.
const NAPLPS_DOMAIN: u8 = 0x21;
const NAPLPS_MULTI_VALUE_LENGTH_SHIFT: u32 = 2;
const NAPLPS_DOMAIN_FORMAT: u8 = DATA_BIT | ((NAPLPS_OPERAND_BYTES - 1) << NAPLPS_MULTI_VALUE_LENGTH_SHIFT);
const _: () = assert!(NAPLPS_DOMAIN_FORMAT == 0x54, "DOMAIN 2/1 5/4, as RAS-6 gives every writer");
const NAPLPS_TEXT: u8 = 0x22;
const NAPLPS_POINT_SET: u8 = 0x24;
const DATA_BIT: u8 = 0x40;
/// TEXT's two fixed-format bytes: no spacing change, path right, no
/// rotation; the cursor and the drawing point move together, no rows.
const NAPLPS_TEXT_FORMAT: [u8; 2] = [DATA_BIT, DATA_BIT];

/// `text`'s lines wrapped into rows of at most `grid`'s columns, at spaces
/// where a line can be broken and through a word longer than a row, as the
/// teletext writer wraps a page (REQ-95).
///
/// # Errors
///
/// The encoder's refusal of a line's text, and more rows than the grid's.
pub fn wrap(
    text: &str,
    language: Option<&str>,
    grid: TextGrid,
) -> Result<Vec<Vec<neoteletext_formats::picture_text::Stretch>>, String> {
    use neoteletext_formats::picture_text::{measure, stretches};
    let encode = |line: &str| stretches(line, language, true).map_err(|error| format!("{line:?}: {error}"));
    let cells = |line: &str| encode(line).map(|run| measure(&run).cells);
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut row = String::new();
        for word in line.split(' ') {
            let candidate = if row.is_empty() { word.to_owned() } else { format!("{row} {word}") };
            if cells(&candidate)? <= grid.columns {
                row = candidate;
                continue;
            }
            if !row.is_empty() {
                rows.push(encode(&row)?);
            }
            // A word longer than a row is cut.
            let mut rest: Vec<char> = word.chars().collect();
            row = String::new();
            while !rest.is_empty() {
                let mut taken = rest.len();
                while taken > 1 && cells(&rest.iter().take(taken).collect::<String>())? > grid.columns {
                    taken = taken.saturating_sub(1);
                }
                let piece: String = rest.drain(..taken).collect();
                if rest.is_empty() {
                    row = piece;
                } else {
                    rows.push(encode(&piece)?);
                }
            }
        }
        rows.push(encode(&row)?);
    }
    let most = usize::try_from(grid.rows).unwrap_or(0);
    if rows.len() > most {
        let last = grid.rows.saturating_sub(1);
        return Err(format!("the text needs {} rows; a page has rows 0 to {last}", rows.len()));
    }
    Ok(rows)
}

/// A page of rows as a ReGIS picture (PAR-10; DEC-7792 item 9): the screen
/// erased, the cell of 16 by 20, row `r` a text part at `P[0,20r]`.
///
/// # Errors
///
/// The encoder's refusal of a row.
pub fn regis_page(rows: &[Vec<neoteletext_formats::picture_text::Stretch>]) -> Result<Vec<u8>, String> {
    let mut out = b"\x1bPp".to_vec();
    let (width, height) = (REGIS_CELL_WIDTH, REGIS_CELL_HEIGHT);
    out.extend_from_slice(format!("S(E)T(S[{width},{height}])T(U[{width},{height}])").as_bytes());
    for (row, stretches) in (0_u32..).zip(rows) {
        let y = REGIS_CELL_HEIGHT.saturating_mul(row);
        out.extend_from_slice(format!("P[0,{y}]").as_bytes());
        neoteletext_formats::picture_text::regis(stretches, &mut out).map_err(|error| error.to_string())?;
    }
    out.extend_from_slice(b"\x1b\\");
    Ok(out)
}

/// A page of rows as a NAPLPS picture (PAR-10, RAS-8): the screen
/// cleared, DOMAIN selecting six-byte operands, the field of RAS-8, each
/// row one text part from the foot of its first cell, SO before each PDI.
/// Every operand is the NAPLPS renderer's own mapping of a raster dot
/// (RAS-2), so the characters land on the cells the renderer draws.
///
/// # Errors
///
/// The encoder's refusal of a row.
pub fn naplps_page(rows: &[Vec<neoteletext_formats::picture_text::Stretch>]) -> Result<Vec<u8>, String> {
    use naplps::{Rounding, dot_steps, multi_value_operand};
    let mut out = vec![SHIFT_OUT];
    out.extend_from_slice(&NAPLPS_RESET_CLEAR);
    // After RESET, which restores the default domain (section 5.3.2.9).
    out.extend_from_slice(&[NAPLPS_DOMAIN, NAPLPS_DOMAIN_FORMAT]);
    multi_value_operand(0, 0, NAPLPS_OPERAND_BYTES, &mut out);
    out.push(NAPLPS_TEXT);
    out.extend_from_slice(&NAPLPS_TEXT_FORMAT);
    let (field_across, field_up) = naplps_field();
    multi_value_operand(field_across, field_up, NAPLPS_OPERAND_BYTES, &mut out);
    for (row, stretches) in (0_u32..).zip(rows) {
        // The point is the character field's origin, its lower left corner
        // (ANSI X3.110-1983 section 5.3.2.3.2, Figure 17): the field lies up
        // and to the right of it, so the point is the dot of the row's
        // first column on its last raster line, 20 r + 19, for the field
        // to cover lines 20 r to 20 r + 19. Rounded down on both axes, so
        // the origin is at or just short of that dot's centre (RAS-8 item 2).
        let foot = NAPLPS_CELL_HEIGHT.saturating_mul(row).saturating_add(NAPLPS_CELL_HEIGHT.saturating_sub(1));
        let (across, up) = dot_steps(0, i64::from(foot), 1, NAPLPS_OPERAND_BYTES, Rounding::Down);
        out.push(SHIFT_OUT);
        out.push(NAPLPS_POINT_SET);
        multi_value_operand(across, up, NAPLPS_OPERAND_BYTES, &mut out);
        out.push(SHIFT_IN);
        neoteletext_formats::picture_text::naplps(stretches, &mut out).map_err(|error| error.to_string())?;
    }
    Ok(out)
}

/// The audio service a static channel's records are written on, as the
/// server writes them (DOC-1951: packets 4/31 of service 0).
pub(crate) const RECORD_SERVICE: u8 = 0;
/// The generation of a static picture's stream: its first and only.
const STATIC_GENERATION: u16 = 1;

/// One sub-page's picture as a static channel or a live connection
/// carries it (PAR-7, PAR-8): its stream, its NAPLPS objects, its links
/// and its cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PictureSource {
    /// The language of the stream, once one is read.
    pub language: Option<Language>,
    /// The stream's bytes, in order, of its latest generation.
    pub stream: Vec<u8>,
    /// The latest generation read.
    pub generation: u16,
    /// The sub-page's NAPLPS objects and the picture's title, from its
    /// `NAPLPS_OBJECTS` record (ANIM-11).
    pub objects: Option<ObjectLayer>,
    /// The links: each drawing or object and its target.
    pub links: Vec<(u16, Vec<u8>)>,
    /// The drawing or object that is the cursor, 0 for none.
    pub cursor: u16,
}

/// A sub-page's NAPLPS objects and the picture's title, as its
/// `NAPLPS_OBJECTS` record gives them (ANIM-11): drawn over the stream's
/// picture by the renderer's `compose` while their generation is the
/// stream's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectLayer {
    /// The generation of the stream they belong to.
    pub generation: u16,
    /// The objects, as the renderer takes them.
    pub objects: Vec<naplps::Object>,
    /// The picture's title, if it has one.
    pub title: Option<String>,
}

/// An object of the record as the NAPLPS renderer takes it: the same
/// fields (ANIM-11).
fn renderer_object(labelled: &neoteletext_web::records::naplps_objects::LabelledObject<'_>) -> naplps::Object {
    use neoteletext_web::records::naplps_objects::ObjectKind;
    let object = &labelled.object;
    let [hover, pressed, alternative] = object.looks;
    naplps::Object {
        number: object.number,
        kind: match object.kind {
            ObjectKind::Macro => naplps::ObjectKind::Macro,
            ObjectKind::Region => naplps::ObjectKind::Region,
        },
        shown: object.shown,
        detectable: object.detectable,
        layer: object.layer,
        order: object.order,
        x: object.x,
        y: object.y,
        width: object.width,
        height: object.height,
        origin_x: object.origin.0,
        origin_y: object.origin.1,
        cover: object.cover,
        hover,
        pressed,
        alternative,
        frames: object.frames.to_vec(),
        label: labelled.label.to_owned(),
    }
}

/// A file of `neottx convert --objects` (PAR-8): the JSON of the program
/// protocol's `naplps_objects` message without `type`, `connections`,
/// `page` and `sub`, read into the renderer's objects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NaplpsObjectsFile {
    /// The objects; at least one with `merge`.
    pub objects: Vec<naplps::Object>,
    /// The picture's title, never with `merge`.
    pub title: Option<String>,
    /// The records merge the objects given into the set, each replacing
    /// the object of its number or added, keeping the others (DEC-8346
    /// item 4).
    pub merge: bool,
}

/// An object as the record's writer takes it.
fn record_object(object: &naplps::Object) -> neoteletext_web::records::naplps_objects::LabelledObject<'_> {
    use neoteletext_web::records::naplps_objects::{LabelledObject, NaplpsObject, ObjectKind};
    LabelledObject {
        object: NaplpsObject {
            number: object.number,
            kind: match object.kind {
                naplps::ObjectKind::Macro => ObjectKind::Macro,
                naplps::ObjectKind::Region => ObjectKind::Region,
            },
            shown: object.shown,
            detectable: object.detectable,
            layer: object.layer,
            order: object.order,
            x: object.x,
            y: object.y,
            width: object.width,
            height: object.height,
            origin: (object.origin_x, object.origin_y),
            cover: object.cover,
            looks: [object.hover, object.pressed, object.alternative],
            frames: &object.frames,
        },
        label: &object.label,
    }
}

/// A copy of a raster, which the image crate does not clone.
fn copy_of(raster: &Raster) -> Raster {
    Raster {
        width: raster.width,
        height: raster.height,
        indices: raster.indices.clone(),
        palette: raster.palette.clone(),
    }
}

/// A sub-page's picture as records, each written by its encoder and so
/// checked by its reader: the stream as REGIS or NAPLPS records of
/// generation 1 from offset 0, then `NAPLPS_OBJECTS`, `DRAWING_LINKS` and
/// `REGIS_CURSOR` (PAR-8). Gives the packets' bytes.
///
/// # Errors
///
/// What a record's writer refuses, as text.
pub fn picture_packets(
    page: neoteletext_core::types::PageAddress,
    subcode: neoteletext_core::types::SubCode,
    language: Language,
    stream: &[u8],
    objects: Option<&NaplpsObjectsFile>,
    links: &[(u16, Vec<u8>)],
    cursor: Option<u16>,
) -> Result<Vec<u8>, String> {
    use neoteletext_web::records::{drawing_links, naplps_objects, regis, regis_cursor};
    let mut out = Vec::new();
    let mut record_id = 0_u8;
    let mut offset = 0_u32;
    let fault = |fault: neoteletext_web::records::RecordFault| format!("{fault:?}");
    for chunk in stream.chunks(regis::MAX_DATA) {
        let record = regis::RegisRecord { page, subcode, generation: STATIC_GENERATION, offset, data: chunk };
        let mut write = |packet: neoteletext_core::packet::Packet| out.extend_from_slice(&packet.bytes);
        match language {
            Language::Regis => regis::encode(record, RECORD_SERVICE, record_id, &mut write),
            Language::Naplps => regis::encode_naplps(record, RECORD_SERVICE, record_id, &mut write),
        }
        .map_err(fault)?;
        record_id = record_id.wrapping_add(1);
        offset = offset.saturating_add(u32::try_from(chunk.len()).map_err(|_| "a chunk passes 32 bits".to_owned())?);
    }
    if let Some(file) = objects {
        let labelled: Vec<naplps_objects::LabelledObject<'_>> = file.objects.iter().map(record_object).collect();
        if file.merge && labelled.is_empty() {
            return Err("`merge` merges at least one object".to_owned());
        }
        // A set larger than one record is a whole record and merging
        // records after it (DEC-8346 item 4); merged objects are merging
        // records alone.
        let place = (page, subcode, STATIC_GENERATION);
        for contents in naplps_objects::records_of(&labelled, file.title.as_deref()) {
            let contents = match contents {
                naplps_objects::Contents::Whole { objects, .. } if file.merge => {
                    naplps_objects::Contents::Merge(objects)
                }
                contents => contents,
            };
            let mut write = |packet: neoteletext_core::packet::Packet| out.extend_from_slice(&packet.bytes);
            naplps_objects::encode_contents(place, &contents, RECORD_SERVICE, record_id, &mut write).map_err(fault)?;
            record_id = record_id.wrapping_add(1);
        }
    }
    if !links.is_empty() {
        let links: Vec<drawing_links::DrawingLink<'_>> =
            links.iter().map(|(drawing, target)| drawing_links::DrawingLink { drawing: *drawing, target }).collect();
        let mut write = |packet: neoteletext_core::packet::Packet| out.extend_from_slice(&packet.bytes);
        let sent =
            drawing_links::encode(page, subcode, &links, RECORD_SERVICE, record_id, &mut write).map_err(fault)?;
        record_id = sent.next_record_id;
    }
    if let Some(drawing) = cursor {
        let record = regis_cursor::RegisCursorRecord { page, subcode, drawing };
        let mut write = |packet: neoteletext_core::packet::Packet| out.extend_from_slice(&packet.bytes);
        regis_cursor::encode(record, RECORD_SERVICE, record_id, &mut write).map_err(fault)?;
    }
    Ok(out)
}

/// The most sub-pages whose pictures a [`PictureStore`] keeps. A static
/// sub-page's file holds one, and a live connection sends the pictures
/// of the sub-pages selected; past this the lowest-numbered is let go, so
/// a channel cannot make the receiver hold more than this many streams of
/// `MAX_PICTURE_STREAM_BYTES` (PAR-8, PAR-17).
pub const MAX_PICTURES_KEPT: usize = 16;

/// The pictures of a file of packets or a live connection, by page and
/// sub-code, as the engine's record reader reads them (PAR-7, PAR-8):
/// each stream's latest generation, a record out of order in it dropping
/// the stream, as a receiver drops it; a stream past
/// `MAX_PICTURE_STREAM_BYTES` dropped as a server refuses to keep it.
#[derive(Clone, Debug, Default)]
pub struct PictureStore {
    pictures: std::collections::BTreeMap<(neoteletext_core::types::PageAddress, u16), PictureSource>,
    version: u64,
}

impl PictureStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The entry of a sub-page, made when it has none, within
    /// [`MAX_PICTURES_KEPT`].
    fn entry(&mut self, key: (neoteletext_core::types::PageAddress, u16)) -> &mut PictureSource {
        if !self.pictures.contains_key(&key)
            && self.pictures.len() >= MAX_PICTURES_KEPT
            && let Some(first) = self.pictures.keys().next().copied()
        {
            self.pictures.remove(&first);
        }
        self.pictures.entry(key).or_default()
    }

    /// Takes one record of the channel; others than a picture's are passed
    /// over.
    pub fn record(&mut self, record: &neoteletext_web::records::ChannelRecord<'_>) {
        use neoteletext_formats::picture_text::MAX_PICTURE_STREAM_BYTES;
        use neoteletext_web::records::ChannelRecord;
        use neoteletext_web::records::naplps_objects::Scope;
        match record {
            ChannelRecord::Regis(stream) | ChannelRecord::Naplps(stream) => {
                let language =
                    if matches!(record, ChannelRecord::Regis(_)) { Language::Regis } else { Language::Naplps };
                let source = self.entry((stream.page, stream.subcode.value()));
                if stream.offset == 0 {
                    let objects = source.objects.take();
                    *source = PictureSource {
                        language: Some(language),
                        generation: stream.generation,
                        links: core::mem::take(&mut source.links),
                        cursor: source.cursor,
                        ..PictureSource::default()
                    };
                    // ObjectLayer for the new generation came first are kept;
                    // an older generation's are dropped (ANIM-11).
                    source.objects = objects.filter(|kept| kept.generation == stream.generation);
                }
                let at = u32::try_from(source.stream.len()).unwrap_or(u32::MAX);
                let fits = source.stream.len().saturating_add(stream.data.len()) <= MAX_PICTURE_STREAM_BYTES;
                if source.generation == stream.generation
                    && source.language == Some(language)
                    && stream.offset == at
                    && fits
                {
                    source.stream.extend_from_slice(stream.data);
                } else {
                    source.stream.clear();
                    source.language = None;
                }
            }
            ChannelRecord::NaplpsObjects(objects) => {
                let source = self.entry((objects.page, objects.subcode.value()));
                let given: Vec<naplps::Object> =
                    objects.labelled_objects().map(|labelled| renderer_object(&labelled)).collect();
                match objects.scope {
                    Scope::Whole => {
                        source.objects = Some(ObjectLayer {
                            generation: objects.generation,
                            objects: given,
                            title: objects.title.map(str::to_owned),
                        });
                    }
                    Scope::Merge => {
                        let kept = source.objects.get_or_insert_with(|| ObjectLayer {
                            generation: objects.generation,
                            ..ObjectLayer::default()
                        });
                        if kept.generation != objects.generation {
                            *kept = ObjectLayer { generation: objects.generation, ..ObjectLayer::default() };
                        }
                        for object in given {
                            match kept.objects.iter_mut().find(|known| known.number == object.number) {
                                Some(known) => *known = object,
                                None => kept.objects.push(object),
                            }
                        }
                    }
                }
            }
            ChannelRecord::DrawingLinks(links) => {
                let source = self.entry((links.page, links.subcode.value()));
                if links.part == 0 {
                    source.links.clear();
                }
                source.links.extend(links.links().map(|link| (link.drawing, link.target.to_vec())));
            }
            ChannelRecord::RegisCursor(cursor) => {
                self.entry((cursor.page, cursor.subcode.value())).cursor = cursor.drawing;
            }
            _ => return,
        }
        self.version = self.version.wrapping_add(1);
    }

    /// The picture of a sub-page, when one is whole.
    #[cfg_attr(
        not(feature = "view"),
        allow(dead_code, reason = "the viewer reads it; a build without the viewer does not")
    )]
    #[must_use]
    pub fn picture(&self, page: neoteletext_core::types::PageAddress, subcode: u16) -> Option<&PictureSource> {
        self.pictures.get(&(page, subcode)).filter(|source| source.language.is_some())
    }

    /// A count that changes whenever a record changes a picture, so that a
    /// receiver draws again only then.
    #[cfg_attr(
        not(feature = "view"),
        allow(dead_code, reason = "the viewer reads it; a build without the viewer does not")
    )]
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Forgets every picture: a new connection's server sends them again.
    #[cfg_attr(
        not(feature = "view"),
        allow(dead_code, reason = "the viewer reads it; a build without the viewer does not")
    )]
    pub fn clear(&mut self) {
        self.pictures.clear();
        self.version = self.version.wrapping_add(1);
    }

    /// The pictures held, by page and sub-code.
    #[must_use]
    pub fn into_pictures(
        self,
    ) -> std::collections::BTreeMap<(neoteletext_core::types::PageAddress, u16), PictureSource> {
        let mut pictures = self.pictures;
        pictures.retain(|_, source| source.language.is_some());
        pictures
    }
}

/// The pictures a file of T42 packets carries, by page and sub-code, read
/// by the engine's record reader as a [`PictureStore`] reads them.
///
/// # Errors
///
/// A record of a retired picture type, 14, 17 or 25, with the message that
/// names the command converting it (DEC-7716 item 8, DEC-7792 item 8).
pub fn pictures_in_t42(
    bytes: &[u8],
) -> Result<std::collections::BTreeMap<(neoteletext_core::types::PageAddress, u16), PictureSource>, String> {
    use neoteletext_core::consts::PACKET_BYTES;
    use neoteletext_web::records::{Read, RecordReader};
    let mut reader = RecordReader::new();
    let mut store = PictureStore::new();
    for packet_bytes in bytes.as_chunks::<PACKET_BYTES>().0 {
        let packet = neoteletext_core::packet::Packet { bytes: *packet_bytes };
        match reader.push(&packet) {
            Read::Record(record) => store.record(&record),
            Read::Retired { picture, .. } => return Err(picture.message().to_owned()),
            _ => {}
        }
    }
    Ok(store.into_pictures())
}

/// A sub-page's picture drawn as [`draw`] draws its stream, with its NAPLPS
/// objects composed over it (ANIM-11, PAR-7), and the picture's title: a
/// ReGIS stream's `D(T'…')` (`Terminal::title`) or the `NAPLPS_OBJECTS`
/// record's (REQ-6644, REQ-6653).
///
/// # Errors
///
/// A font or set the renderer refuses, as text.
pub fn draw_source(source: &PictureSource, fonts: &Fonts) -> Result<(Raster, Findings, Option<String>), String> {
    match source.language {
        Some(Language::Regis) => {
            let (raster, findings, title) = draw_regis_titled(&source.stream, fonts)?;
            Ok((raster, findings, title))
        }
        Some(Language::Naplps) => {
            let objects = source.objects.as_ref().filter(|objects| objects.generation == source.generation);
            let (raster, findings) = draw_naplps_with(&source.stream, fonts, objects)?;
            Ok((raster, findings, objects.and_then(|objects| objects.title.clone())))
        }
        None => Err("the sub-page carries no whole picture".to_owned()),
    }
}

/// `raster` enlarged `across` times across and `down` times down.
#[must_use]
pub fn scaled(raster: &Raster, across: usize, down: usize) -> Raster {
    let (across, down) = (across.max(1), down.max(1));
    let width = raster.width.saturating_mul(across);
    let mut indices = Vec::with_capacity(width.saturating_mul(raster.height).saturating_mul(down));
    for row in raster.indices.chunks(raster.width.max(1)) {
        let line: Vec<u8> = row.iter().flat_map(|&index| core::iter::repeat_n(index, across)).collect();
        for _ in 0..down {
            indices.extend_from_slice(&line);
        }
    }
    Raster { width, height: raster.height.saturating_mul(down), indices, palette: raster.palette.clone() }
}

/// The rows of a teletext page: row 0 the header, row 24 the coloured-key
/// prompts (EN 300 706 clause 9.3).
const PAGE_ROWS: usize = neoteletext_core::consts::ROWS;
const HEADER_ROW: usize = 0;
const PROMPT_ROW: usize = PAGE_ROWS - 1;
/// The lines of a teletext row drawn with a picture: one text row's height,
/// 20 lines, the 40-cell row at the picture's width, so at double width
/// (layout H2, DEC-7716 item 9, DEC-7792 item 10).
pub const ROW_LINES: usize = CELL_HEIGHT;
/// The size of a picture laid out with its rows 0 and 24 (PAR-31, layout
/// H2): 960 by 580; 960 by 560 when the page shows no prompts.
#[cfg_attr(
    not(feature = "view"),
    allow(dead_code, reason = "`view` sizes its pictures by it, and this build has no `view`")
)]
pub const FRAMED_SIZE: (usize, usize) = (PICTURE_WIDTH, PICTURE_HEIGHT + 2 * ROW_LINES);

/// Row `row` of `page`, a whole page's raster, resampled to `width` by
/// `height` pixels (nearest neighbour), its indices raised by `offset`.
fn page_row(page: &Raster, row: usize, (width, height): (usize, usize), offset: u8) -> Vec<u8> {
    let row_lines = page.height / PAGE_ROWS;
    let mut out = Vec::with_capacity(width.saturating_mul(height));
    for line in 0..height {
        let source_line = row
            .saturating_mul(row_lines)
            .saturating_add(line.saturating_mul(row_lines).checked_div(height).unwrap_or(0));
        for x in 0..width {
            let source_x = x.saturating_mul(page.width).checked_div(width).unwrap_or(0);
            let index = page.indices.get(source_line.saturating_mul(page.width).saturating_add(source_x));
            out.push(index.copied().unwrap_or(0).saturating_add(offset));
        }
    }
    out
}

/// A picture laid out with row 0 of its sub-page's teletext page above it
/// and, when `keyed` (the page shows coloured-key prompts), row 24 beneath,
/// as the browser lays it out (PAR-7, PAR-31; layout H2, DEC-7716 item 9,
/// DEC-7792 item 10): each row 20 lines at the picture's width, the
/// 40-cell row at double width, so that neither covers the picture, of
/// either language. `page` is the sub-page's teletext page drawn whole,
/// without transparency. The picture is given alone when the two palettes
/// do not fit one image's 256 entries.
#[must_use]
pub fn framed(picture: &Raster, page: &Raster, keyed: bool) -> Raster {
    let combined = picture.palette.len().saturating_add(page.palette.len());
    let Ok(offset) = u8::try_from(picture.palette.len()) else { return copy_of(picture) };
    if combined > usize::from(u8::MAX) + 1 || page.height < PAGE_ROWS || page.width == 0 {
        return copy_of(picture);
    }
    let mut palette = picture.palette.clone();
    palette.extend_from_slice(&page.palette);
    let size = (picture.width, ROW_LINES);
    let mut indices = page_row(page, HEADER_ROW, size, offset);
    indices.extend_from_slice(&picture.indices);
    let mut height = picture.height.saturating_add(ROW_LINES);
    if keyed {
        indices.extend(page_row(page, PROMPT_ROW, size, offset));
        height = height.saturating_add(ROW_LINES);
    }
    Raster { width: picture.width, height, indices, palette }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "a test panics on what it rules out, and does arithmetic on the page's own small figures"
    )]
    use super::*;

    // PAR-8, TODO-6808: the largest picture a static sub-page carries, its
    // stream at MAX_PICTURE_STREAM_BYTES and every drawing link at the
    // longest target, takes no more than the records' bound every reader
    // adds to a page's, and its stream's records no more than the share
    // the bound gives them.
    #[test]
    fn the_largest_picture_fits_the_records_bound() {
        use neoteletext_formats::page::LINK_TARGET_BYTES;
        use neoteletext_formats::picture_text::MAX_PICTURE_STREAM_BYTES;
        use neoteletext_web::records::{drawing_links, picture_records_bytes};
        let page = neoteletext_core::types::PageAddress::from_mpp(0x200).unwrap();
        let subcode = neoteletext_core::types::SubCode::new(1);
        let stream = vec![b' '; MAX_PICTURE_STREAM_BYTES];
        let target = format!("https://{}", "a".repeat(LINK_TARGET_BYTES - "https://".len())).into_bytes();
        let links: Vec<(u16, Vec<u8>)> = (1..=u16::try_from(drawing_links::MAX_DRAWING_LINKS).unwrap())
            .map(|drawing| (drawing, target.clone()))
            .collect();
        let written = picture_packets(page, subcode, Language::Regis, &stream, None, &links, Some(1)).unwrap();
        assert!(written.len() <= picture_records_bytes(MAX_PICTURE_STREAM_BYTES), "{}", written.len());
        let stream_only = picture_packets(page, subcode, Language::Regis, &stream, None, &[], None).unwrap();
        assert!(stream_only.len() <= picture_records_bytes(MAX_PICTURE_STREAM_BYTES) - picture_records_bytes(0));
    }

    // PAR-7, DEC-7789: a ReGIS file of bare commands draws on the 960 by
    // 540 screen, to its last column and row.
    #[test]
    fn a_regis_file_draws_on_the_960_by_540_screen() {
        let (raster, findings) =
            draw(Language::Regis, b"W(I3)P[100,100]V[200,100]P[959,539]V[959,539]", &Fonts::default()).unwrap();
        assert_eq!((raster.width, raster.height), (960, 540));
        assert_eq!(raster.indices[100 * 960 + 150], 3);
        assert_eq!(raster.indices[539 * 960 + 959], 3, "the last pixel");
        assert!(!findings.refused);
    }

    // PAR-7, PAR-12: text in a provided alphabet draws the engine's glyph.
    #[test]
    fn a_regis_provided_alphabet_draws_the_engine_glyphs() {
        let mut bytes = Vec::new();
        let run = neoteletext_formats::picture_text::stretches("Ω", Some("el"), false).unwrap();
        neoteletext_formats::picture_text::regis(&run, &mut bytes).unwrap();
        let (raster, _) = draw(Language::Regis, &bytes, &Fonts::default()).unwrap();
        assert!(raster.indices.iter().any(|&index| index != 0));
    }

    // PAR-7, RAS-11 (DEC-7716 items 1 and 2): a NAPLPS picture is its own
    // raster of 960 by 540, with no first line: a rectangle from the unit
    // screen's origin as wide and high as one-byte operands reach covers
    // every line, 0 to 539, from dot 0 on each.
    #[test]
    fn a_naplps_file_draws_on_its_whole_960_by_540_raster() {
        // SO, RECT FILLED from (0, 0) by the largest one-byte size.
        let (raster, findings) = draw(Language::Naplps, &[0x0E, 0x31, 0x5B, 0x7F, 0x7F], &Fonts::default()).unwrap();
        let (cleared, _) = draw(Language::Naplps, &[0x0E], &Fonts::default()).unwrap();
        assert_eq!((raster.width, raster.height), (960, 540));
        let drawn = |x: usize, y: usize| raster.indices[y * 960 + x] != cleared.indices[y * 960 + x];
        assert!((0..540).all(|line| drawn(0, line)), "every line from dot 0");
        assert!(drawn(900, 0) && drawn(900, 539), "the first and last lines across");
        assert!(!findings.refused);
    }

    // PAR-7: `check` sees a NAPLPS stream past its work allowance
    // (naplps::limits::WORK_CAP, which every byte a macro expands to is
    // paid from) as a refusal.
    #[test]
    fn a_naplps_stream_past_the_work_allowance_is_refused() {
        // The macro set into G2 as a 96-character set (ANSI X3.110-1983
        // Table 1), so that SS2 and a code call the macro.
        const MACROS_INTO_G2: [u8; 4] = [0x1B, 0x2E, 0x20, 0x7A];
        const SS2: u8 = 0x19;
        const DEF_MACRO: u8 = 0x80;
        const END: u8 = 0x85;
        // Sixteen macros, each calling the next sixty times: 60^16 bytes of
        // expansion, far past what the allowance pays for.
        const LEVELS: u8 = 16;
        const CALLS: usize = 60;
        const FIRST: u8 = 0x21;
        let mut bytes = MACROS_INTO_G2.to_vec();
        for number in FIRST..FIRST + LEVELS {
            bytes.extend_from_slice(&[DEF_MACRO, number]);
            for _ in 0..CALLS {
                bytes.extend_from_slice(&[SS2, number + 1]);
            }
        }
        bytes.extend_from_slice(&[DEF_MACRO, FIRST + LEVELS, b'x', END, SS2, FIRST, b'a']);
        let (_, findings) = draw(Language::Naplps, &bytes, &Fonts::default()).unwrap();
        assert!(findings.refused, "{findings:?}");
        assert!(
            findings.lines.iter().any(|line| line.contains(naplps::Refusal::WorkLimit.name())),
            "the refusal is the work allowance's: {findings:?}"
        );
    }

    // PAR-10 (DEC-7716 item 4, DEC-7792 item 9): a page's grid is its
    // language's, 60 by 27 for ReGIS and 80 by 27 for NAPLPS; a longer line
    // wraps; each row is a text part drawn without a refusal in both.
    #[test]
    fn text_pages_wrap_and_draw_in_both_languages() {
        let (regis_grid, naplps_grid) = (Language::Regis.text_grid(), Language::Naplps.text_grid());
        assert_eq!(regis_grid, TextGrid { columns: 60, rows: 27 });
        assert_eq!(naplps_grid, TextGrid { columns: 80, rows: 27 });
        // 70 cells: two rows of ReGIS, one of NAPLPS.
        let long = "word ".repeat(14);
        assert_eq!(wrap(long.trim_end(), None, regis_grid).unwrap().len(), 2);
        assert_eq!(wrap(long.trim_end(), None, naplps_grid).unwrap().len(), 1);
        for (text, language) in [
            ("Grüße aus Köln", Some("de")),
            ("Привет мир", Some("ru")),
            ("שלום עולם", Some("he")),
            ("مرحبا", Some("ar")),
        ] {
            let rows = wrap(text, language, regis_grid).unwrap();
            let (regis, found) = draw(Language::Regis, &regis_page(&rows).unwrap(), &Fonts::default()).unwrap();
            assert!(!found.refused && regis.indices.iter().any(|&index| index != 0), "{text}");
            let rows = wrap(text, language, naplps_grid).unwrap();
            let (naplps, found) = draw(Language::Naplps, &naplps_page(&rows).unwrap(), &Fonts::default()).unwrap();
            assert!(!found.refused, "{text}: {found:?}");
            assert_eq!(found.lines, Vec::<String>::new(), "{text}: nothing passed over");
            let border = naplps.indices[0];
            assert!(naplps.indices.iter().any(|&index| index != border), "{text}");
        }
        for grid in [regis_grid, naplps_grid] {
            assert_eq!(wrap(&"x\n".repeat(27), None, grid).unwrap().len(), 27, "rows 0 to 26");
            assert!(wrap(&"x\n".repeat(28), None, grid).is_err(), "28 rows");
        }
    }

    /// The raster lines on which a drawn picture differs from its first
    /// pixel's colour.
    fn lines_drawn(raster: &Raster) -> Vec<usize> {
        let background = raster.indices[0];
        let rows = raster.indices.chunks(raster.width).enumerate();
        rows.filter(|(_, row)| row.iter().any(|&index| index != background)).map(|(line, _)| line).collect()
    }

    /// The pixels of `raster` not of its first pixel's colour.
    fn lit(raster: &Raster) -> Vec<(usize, usize)> {
        raster
            .indices
            .chunks(raster.width)
            .enumerate()
            .flat_map(|(y, row)| {
                row.iter().enumerate().filter(|(_, index)| **index != raster.indices[0]).map(move |(x, _)| (x, y))
            })
            .collect()
    }

    // PAR-10, DEC-7792 item 9: the ReGIS page's cell is 16 by 20, a unit
    // cell the VT340 can make (a multiple of 8, the manual's chapter 7,
    // "Unit Cell Size"). Drawn, a letter is at least as wide as the
    // teletext glyph it scales up from, within its cell, row 0 on lines 0
    // to 19; and row 26 column 59's glyph lies on pixels 944 to 959 of
    // lines 520 to 539, the screen's last cell.
    #[test]
    fn regis_text_pages_draw_glyphs_scaled_up_into_their_cell() {
        let set = 1;
        let glyph = rows(&GlyphSet::noto_teletext(), set, b'H');
        let bits = glyph.iter().fold(0_u16, |all, row| all | row);
        let teletext_width = usize::try_from(16 - bits.leading_zeros() - bits.trailing_zeros()).unwrap();
        let grid = Language::Regis.text_grid();
        let page = wrap("H", Some("en"), grid).unwrap();
        let (raster, found) = draw(Language::Regis, &regis_page(&page).unwrap(), &Fonts::default()).unwrap();
        assert!(!found.refused, "{found:?}");
        let first = lit(&raster);
        let (left, right) = (first.iter().map(|p| p.0).min().unwrap(), first.iter().map(|p| p.0).max().unwrap());
        assert!(right - left + 1 >= teletext_width, "drawn {left} to {right}, the glyph {teletext_width} wide");
        assert!(right < 16, "within the first cell: {right}");
        assert!(first.iter().all(|p| (0..20).contains(&p.1)), "{first:?}");
        // The last cell: 26 empty rows, then a row of 59 Hs and an I, whose
        // glyph is drawn alone on pixels 944 to 959 of lines 520 to 539.
        let last = format!("{}{}I", "\n".repeat(26), "H".repeat(59));
        let page = wrap(&last, Some("en"), grid).unwrap();
        assert_eq!(page.len(), 27);
        let (raster, found) = draw(Language::Regis, &regis_page(&page).unwrap(), &Fonts::default()).unwrap();
        assert!(!found.refused, "{found:?}");
        let last = lit(&raster);
        assert!(last.iter().all(|&(_, y)| (520..540).contains(&y)), "row 26 alone");
        let (h_page, _) =
            draw(Language::Regis, &regis_page(&wrap("H", Some("en"), grid).unwrap()).unwrap(), &Fonts::default())
                .unwrap();
        let h: Vec<(usize, usize)> = lit(&h_page);
        let i_cell: Vec<(usize, usize)> =
            last.iter().filter(|&&(x, _)| x >= 944).map(|&(x, y)| (x - 944, y - 520)).collect();
        assert!(!i_cell.is_empty() && i_cell != h, "the I in the last cell: {i_cell:?}");
        let h_cells: Vec<(usize, usize)> = last.iter().filter(|&&(x, _)| x < 16).map(|&(x, y)| (x, y - 520)).collect();
        assert_eq!(h_cells, h, "column 0's H, as row 0's");
    }

    // PAR-10, TODO-6815: a NAPLPS character field lies up and to the right
    // of the drawing point (ANSI X3.110-1983 section 5.3.2.3.2), so each
    // row's text is on its own row's raster lines, 20 r to 20 r + 19, not
    // the row above.
    #[test]
    fn naplps_text_pages_draw_each_row_on_its_own_lines() {
        let rows = wrap("HHHH\nHHHH", None, Language::Naplps.text_grid()).unwrap();
        let (raster, found) = draw(Language::Naplps, &naplps_page(&rows).unwrap(), &Fonts::default()).unwrap();
        assert!(!found.refused, "{found:?}");
        let lines = lines_drawn(&raster);
        let row_of = |line: &usize| line / CELL_HEIGHT;
        assert!(lines.iter().all(|line| (0..=1).contains(&row_of(line))), "{lines:?}");
        assert!(lines.iter().any(|line| row_of(line) == 0), "{lines:?}");
        assert!(lines.iter().any(|line| row_of(line) == 1), "{lines:?}");
    }

    /// The code of row `row`, column `column` of RAS-8's full page: the G0
    /// Latin English code 0x21 + ((r + c) mod 94).
    fn full_page_code(row: u32, column: u32) -> u8 {
        const FIRST: u32 = 0x21;
        const PRINTABLE: u32 = 94;
        u8::try_from(FIRST + (row + column) % PRINTABLE).unwrap()
    }

    // RAS-8 (DEC-7716 items 4 and 6; PAR-10, TODO-6852): the test every
    // writer of NAPLPS text passes. write-text's page of rows 0 to 26, each
    // 80 characters of G0 Latin English (set 1 of FONT_SETS), drawn by the
    // NAPLPS renderer on the receiver's 960 by 540 canvas with the engine's
    // Noto Teletext glyphs, puts every character exactly on its 12 by 20
    // cell: glyph column k on dot 12 c + k and glyph line j on raster line
    // 20 r + j, every one of the cell's 240 dots its glyph's (the drawing
    // colour where the glyph is inked, the cleared screen's elsewhere),
    // with no drift along a run of 80. The writer of 40 columns on the 480
    // by 460 canvas wrote a field of 3,276 by 4,452 steps, two cells wide on
    // the new raster, and fails it.
    #[test]
    fn naplps_text_pages_keep_each_character_in_its_column() {
        const LATIN_ENGLISH: u8 = 1;
        assert_eq!(FONT_SETS[usize::from(LATIN_ENGLISH)].0, "G0-Latin-English");
        assert_eq!(naplps_field(), (1_638, 2_730), "RAS-8 item 1, DEC-7716 item 4");
        let grid = Language::Naplps.text_grid();
        let page: Vec<Vec<neoteletext_formats::picture_text::Stretch>> = (0..grid.rows)
            .map(|row| {
                let codes = (0..grid.columns).map(|column| full_page_code(row, column)).collect();
                vec![neoteletext_formats::picture_text::Stretch { set: LATIN_ENGLISH, codes, ..Default::default() }]
            })
            .collect();
        let (raster, found) = draw(Language::Naplps, &naplps_page(&page).unwrap(), &Fonts::default()).unwrap();
        assert!(!found.refused, "{found:?}");
        assert_eq!(found.lines, Vec::<String>::new(), "nothing passed over");
        let glyphs = GlyphSet::noto_teletext();
        let at = |x: usize, y: usize| raster.indices[y * raster.width + x];
        let ink = |rows: &[u16; CELL_HEIGHT], dot: usize, line: usize| rows[line] >> (CELL_WIDTH - 1 - dot) & 1 != 0;
        // The drawing colour and the cleared screen's, from the first cell.
        let first = rows(&glyphs, LATIN_ENGLISH, full_page_code(0, 0));
        let cell_dots = || (0..CELL_HEIGHT).flat_map(|line| (0..CELL_WIDTH).map(move |dot| (dot, line)));
        let (inked, bare) = (
            cell_dots().find(|&(dot, line)| ink(&first, dot, line)).unwrap(),
            cell_dots().find(|&(dot, line)| !ink(&first, dot, line)).unwrap(),
        );
        let (drawing, cleared) = (at(inked.0, inked.1), at(bare.0, bare.1));
        assert_ne!(drawing, cleared);
        let mut wrong = Vec::new();
        for row in 0..grid.rows {
            for column in 0..grid.columns {
                let glyph = rows(&glyphs, LATIN_ENGLISH, full_page_code(row, column));
                let (left, top) = (CELL_WIDTH * column as usize, CELL_HEIGHT * row as usize);
                let right = cell_dots().all(|(dot, line)| {
                    at(left + dot, top + line) == if ink(&glyph, dot, line) { drawing } else { cleared }
                });
                if !right {
                    wrong.push((row, column));
                }
            }
        }
        assert_eq!(wrong, [], "every one of the 2,160 cells is exactly its glyph");
    }

    // PAR-31, layout H2 (DEC-7716 item 9, DEC-7792 item 10): a picture of
    // either language is stacked below row 0 of its page, and above row 24
    // when the page shows prompts, each row 20 lines at the picture's
    // width, its 40 cells at double width; the picture's palette first and
    // the page's after it.
    #[test]
    fn a_picture_is_framed_by_its_page_rows() {
        use neoteletext_core::consts::{PAGE_HEIGHT, PAGE_WIDTH};
        let red = Rgba::opaque(255, 0, 0);
        let page_palette = vec![Rgba::opaque(0, 0, 0), Rgba::opaque(0, 0, 255)];
        // A page whose row 0 has colour 1 in its first cell alone, and every
        // other row colour 0.
        let mut page_indices = vec![0_u8; PAGE_WIDTH * PAGE_HEIGHT];
        for line in 0..CELL_HEIGHT {
            page_indices[line * PAGE_WIDTH..line * PAGE_WIDTH + CELL_WIDTH].fill(1);
        }
        let page = Raster { width: PAGE_WIDTH, height: PAGE_HEIGHT, indices: page_indices, palette: page_palette };
        let picture = Raster { width: 960, height: 540, indices: vec![0; 960 * 540], palette: vec![red] };
        assert_eq!(FRAMED_SIZE, (960, 580));
        let keyed = framed(&picture, &page, true);
        assert_eq!((keyed.width, keyed.height), FRAMED_SIZE);
        assert_eq!(keyed.palette.len(), 3);
        assert_eq!(keyed.indices[19 * 960 + 23], 2, "row 0's first cell, 24 pixels wide, on lines 0 to 19");
        assert_eq!(keyed.indices[19 * 960 + 24], 1, "row 0's second cell");
        assert_eq!(keyed.indices[20 * 960], 0, "the picture from line 20");
        assert_eq!(keyed.indices[559 * 960 + 959], 0, "the picture to line 559");
        assert_eq!(keyed.indices[560 * 960], 1, "row 24 from line 560, in the page's colour 0");
        let headed = framed(&picture, &page, false);
        assert_eq!((headed.width, headed.height), (960, 560), "no prompts, no row 24");
        assert_eq!(headed.indices[..], keyed.indices[..960 * 560]);
    }

    // PAR-8, PAR-17: a store keeps at most MAX_PICTURES_KEPT sub-pages'
    // pictures, and drops a stream that would pass MAX_PICTURE_STREAM_BYTES.
    #[test]
    fn a_store_is_bounded() {
        use neoteletext_core::types::{PageAddress, SubCode};
        use neoteletext_formats::picture_text::MAX_PICTURE_STREAM_BYTES;
        use neoteletext_web::records::ChannelRecord;
        use neoteletext_web::records::regis::{MAX_DATA, RegisRecord};
        let page = PageAddress::from_mpp(0x200).unwrap();
        let mut store = PictureStore::new();
        for sub in 0..=u16::try_from(MAX_PICTURES_KEPT).unwrap() {
            let record = RegisRecord { page, subcode: SubCode::new(sub), generation: 1, offset: 0, data: b"P[0,0]" };
            store.record(&ChannelRecord::Regis(record));
        }
        assert_eq!(store.clone().into_pictures().len(), MAX_PICTURES_KEPT);
        let data = vec![b' '; MAX_DATA];
        let mut offset = 0_u32;
        while usize::try_from(offset).unwrap() <= MAX_PICTURE_STREAM_BYTES {
            let record = RegisRecord { page, subcode: SubCode::new(1), generation: 2, offset, data: &data };
            store.record(&ChannelRecord::Regis(record));
            offset += u32::try_from(MAX_DATA).unwrap();
        }
        assert!(store.picture(page, 1).is_none(), "a stream past the bound is dropped");
    }

    #[test]
    fn languages_by_name() {
        assert_eq!(language_of("a/b.regis"), Some(Language::Regis));
        assert_eq!(language_of("b.NAP"), Some(Language::Naplps));
        assert_eq!(language_of("b.naplps"), Some(Language::Naplps));
        assert_eq!(language_of("b.t42"), None);
    }
}
