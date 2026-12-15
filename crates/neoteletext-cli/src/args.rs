//! The command line's one specification (REQ-CLI-001, REQ-CLI-002): every
//! command and option, as [`crate::command_line`] reads them, and the
//! arguments each command is given.

use crate::command_line::{self, Arg, Choice, Command as Spec, Matches, Outcome, Value, decimal};
use crate::commands::{
    ConvertTarget, ImageFormat, MAX_REGIS_SOURCE_BYTES, MAX_SEQUENCE_TICKS, Picture, PictureChoice, SliceGeometry,
};
use neoteletext_core::colour::ColourMap;
use neoteletext_core::config::RomVariant;
use neoteletext_core::consts::{COLOUR_MAP_ENTRIES, COLOUR_TRANSPARENT};
use neoteletext_core::types::Rgb12;
use std::ffi::OsString;
use std::path::PathBuf;

/// The command line read: the command chosen and its arguments.
#[derive(Debug)]
pub struct Cli {
    pub(crate) command: Command,
}

impl Cli {
    /// Reads `arguments`, the command line after the program's name.
    ///
    /// # Errors
    /// What to print instead of running, and whether it is a usage error
    /// for standard error and exit status 2, or help or the version for
    /// standard output and status 0.
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, (String, bool)> {
        match command_line::parse(&NEOTTX, arguments) {
            Outcome::Run(matches) => Ok(Self { command: Command::read(&matches) }),
            Outcome::Print { text, error } => Err((text, error)),
        }
    }
}

/// Options every command accepts (REQ-CLI-002).
#[allow(clippy::struct_excessive_bools, reason = "each flag is a separate command-line switch")]
#[derive(Debug, Clone)]
pub struct Common {
    /// The input: a file, `-`, a live feed or an address.
    pub input: String,
    /// `--format`.
    pub format: Option<FormatChoice>,
    /// `--profile`.
    pub profile: String,
    /// `--pid`.
    pub pid: Option<u16>,
    /// `--program`.
    pub program: Option<u16>,
    /// `--duration`.
    pub duration: Option<u64>,
    /// `--walk`.
    pub walk: bool,
    /// `--pages`.
    pub pages: usize,
    /// `--region`.
    pub region: Option<u8>,
    /// `--parity`.
    pub parity: Option<ParityChoice>,
    /// `--level`.
    pub level: Option<LevelChoice>,
    /// `--no-rounding`.
    pub no_rounding: bool,
    /// `--single-start-box`.
    pub single_start_box: bool,
    /// `--variant`.
    pub variant: Option<RomVariant>,
    /// `--colours`.
    pub colours: Option<&'static [Rgb12; COLOUR_MAP_ENTRIES]>,
    /// `--dump-repeated-rows`.
    pub dump_repeated_rows: bool,
    /// `-v`, counted.
    pub verbose: u8,
    /// `--no-sandbox`.
    pub no_sandbox: bool,
    /// `--allow-local`, every use read as one list (REQ-7487); none when
    /// it was not given.
    pub allow_local: Option<neoteletext_local_access::AllowList>,
    /// `--proxy`.
    pub proxy: Option<String>,
}

impl Common {
    fn read(matches: &Matches) -> Self {
        Self {
            input: matches.text("input").unwrap_or_default(),
            format: matches.choice("format", &FormatChoice::ALL),
            profile: matches.text("profile").unwrap_or_default(),
            pid: matches.get("pid"),
            program: matches.get("program"),
            duration: matches.get("duration"),
            walk: matches.flag("walk"),
            pages: matches.get("pages").unwrap_or(neoteletext_app::session::DEFAULT_PAGES),
            region: matches.get("region"),
            parity: matches.choice("parity", &ParityChoice::ALL),
            level: matches.choice("level", &LevelChoice::ALL),
            no_rounding: matches.flag("no_rounding"),
            single_start_box: matches.flag("single_start_box"),
            variant: matches.read("variant", parse_rom_variant),
            // Made once for the run and kept as long as it, as the
            // configuration's reference to them must (DEC-2482).
            colours: matches.read("colours", colour_map).map(|map| &*Box::leak(Box::new(map))),
            dump_repeated_rows: matches.flag("dump_repeated_rows"),
            verbose: matches.count("verbose"),
            no_sandbox: matches.flag("no_sandbox"),
            allow_local: matches.local_access("allow_local"),
            proxy: matches.text("proxy"),
        }
    }
}

/// Formats that can be named with `--format` (REQ-INP-005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatChoice {
    /// 42-byte packets.
    T42,
    /// 42-byte packets, bit-reversed.
    T42Reversed,
    /// 43-byte packets with the framing code.
    T42Framed,
    /// 45-byte packets with run-in and framing code.
    T42RunIn,
    /// MPEG transport stream, 188-byte packets.
    Ts,
    /// 192-byte transport stream packets.
    M2ts,
    /// 204-byte transport stream packets.
    Ts204,
    /// Raw PES packets.
    Pes,
    /// Linux sliced VBI records, little-endian.
    Sliced,
    /// Linux sliced VBI records, big-endian.
    SlicedBe,
    /// TTI page files.
    Tti,
    /// EP1 page files.
    Ep1,
    /// edit.tf or zxnet page addresses.
    Edittf,
    /// Raw screen dumps.
    Dump,
}

impl FormatChoice {
    /// Every format, in the order of [`Self::CHOICES`].
    const ALL: [Self; 14] = [
        Self::T42,
        Self::T42Reversed,
        Self::T42Framed,
        Self::T42RunIn,
        Self::Ts,
        Self::M2ts,
        Self::Ts204,
        Self::Pes,
        Self::Sliced,
        Self::SlicedBe,
        Self::Tti,
        Self::Ep1,
        Self::Edittf,
        Self::Dump,
    ];
    /// Their names and meanings.
    const CHOICES: [Choice; 14] = [
        Choice::new("t42", "42-byte packets"),
        Choice::new("t42-reversed", "42-byte packets, bit-reversed"),
        Choice::new("t42-framed", "43-byte packets with the framing code"),
        Choice::new("t42-run-in", "45-byte packets with run-in and framing code"),
        Choice::new("ts", "MPEG transport stream, 188-byte packets"),
        Choice::new("m2ts", "192-byte transport stream packets"),
        Choice::new("ts204", "204-byte transport stream packets"),
        Choice::new("pes", "Raw PES packets"),
        Choice::new("sliced", "Linux sliced VBI records, little-endian"),
        Choice::new("sliced-be", "Linux sliced VBI records, big-endian"),
        Choice::new("tti", "TTI page files"),
        Choice::new("ep1", "EP1 page files"),
        Choice::new("edittf", "edit.tf or zxnet page addresses"),
        Choice::new("dump", "Raw screen dumps"),
    ];
}

/// Parity policy names (decision E.8).
#[derive(Clone, Copy, Debug)]
pub enum ParityChoice {
    /// Keep the last character that passed.
    KeepGood,
    /// Show failed characters as spaces.
    Space,
    /// Show a visible error marker.
    Marker,
}

impl ParityChoice {
    /// Every policy, in the order of [`Self::CHOICES`].
    const ALL: [Self; 3] = [Self::KeepGood, Self::Space, Self::Marker];
    /// Their names and meanings.
    const CHOICES: [Choice; 3] = [
        Choice::new("keep-good", "Keep the last character that passed"),
        Choice::new("space", "Show failed characters as spaces"),
        Choice::new("marker", "Show a visible error marker"),
    ];
}

/// Presentation levels (REQ-CLI-007, decision E.40).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelChoice {
    /// Level 1.0.
    Level1,
    /// Level 1.5.
    Level15,
    /// Level 2.5.
    Level25,
    /// Level 3.5.
    Level35,
}

impl LevelChoice {
    /// Every level, in the order of [`Self::CHOICES`].
    const ALL: [Self; 4] = [Self::Level1, Self::Level15, Self::Level25, Self::Level35];
    /// Their names and meanings.
    const CHOICES: [Choice; 4] = [
        Choice::new("1", "Level 1.0"),
        Choice::new("1.5", "Level 1.5"),
        Choice::new("2.5", "Level 2.5"),
        Choice::new("3.5", "Level 3.5"),
    ];
}

/// Terminal display choices (REQ-RND-029).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsChoice {
    /// Detect.
    Auto,
    /// The kitty graphics protocol.
    Kitty,
    /// Sixel graphics.
    Sixel,
    /// iTerm2 inline images.
    Iterm2,
    /// Characters with ANSI colour.
    Text,
}

impl GraphicsChoice {
    /// Every display, in the order of [`Self::CHOICES`].
    const ALL: [Self; 5] = [Self::Auto, Self::Kitty, Self::Sixel, Self::Iterm2, Self::Text];
    /// Their names and meanings.
    const CHOICES: [Choice; 5] = [
        Choice::new("auto", "Detect"),
        Choice::new("kitty", "The kitty graphics protocol"),
        Choice::new("sixel", "Sixel graphics"),
        Choice::new("iterm2", "iTerm2 inline images"),
        Choice::new("text", "Characters with ANSI colour"),
    ];
}

/// Raster options shared by `show`, `render` and `view`.
#[derive(Debug, Clone)]
pub struct RasterArgs {
    /// `--scale`.
    pub scale: usize,
    /// `--aspect`.
    pub aspect: bool,
    /// `--reveal`.
    pub reveal: bool,
    /// `--font`.
    pub font: Option<PathBuf>,
    /// `--font-sha256`.
    pub font_sha256: Option<String>,
    /// `--regis-font`.
    pub regis_font: Option<PathBuf>,
    /// `--naplps-font`.
    pub naplps_font: Option<PathBuf>,
}

impl RasterArgs {
    fn read(matches: &Matches) -> Self {
        Self {
            scale: matches.get("scale").unwrap_or_default(),
            aspect: matches.flag("aspect"),
            reveal: matches.flag("reveal"),
            font: matches.path("font"),
            font_sha256: matches.text("font_sha256"),
            regis_font: matches.path("regis_font"),
            naplps_font: matches.path("naplps_font"),
        }
    }
}

/// A picture written into a static channel's sub-page (`convert --to
/// channel`, renderer parity PAR-8): the sub-page is `--page`'s.
#[derive(Debug, Clone, Default)]
pub struct ChannelPictureArgs {
    /// `--regis`.
    pub regis: Option<PathBuf>,
    /// `--naplps`.
    pub naplps: Option<PathBuf>,
    /// `--objects`.
    pub objects: Option<PathBuf>,
    /// `--links`.
    pub links: Option<PathBuf>,
    /// `--cursor`.
    pub cursor: Option<u16>,
}

impl ChannelPictureArgs {
    fn read(matches: &Matches) -> Self {
        Self {
            regis: matches.path("regis"),
            naplps: matches.path("naplps"),
            objects: matches.path("objects"),
            links: matches.path("links"),
            cursor: matches.get("cursor"),
        }
    }
}

/// The image sequence of `render`: a page played on the presentation
/// clock, sixty ticks a second, and written as numbered images.
#[derive(Debug, Clone)]
pub struct SequenceArgs {
    /// `--frames`.
    pub frames: Option<u32>,
    /// `--frame-step`.
    pub frame_step: u32,
    /// `--script`.
    pub script: Option<PathBuf>,
}

impl SequenceArgs {
    fn read(matches: &Matches) -> Self {
        Self {
            frames: matches.get("frames"),
            frame_step: matches.get("frame_step").unwrap_or(DEFAULT_FRAME_STEP),
            script: matches.path("script"),
        }
    }
}

/// The commands, each with its arguments.
#[derive(Debug)]
pub(crate) enum Command {
    List {
        common: Common,
    },
    Show {
        common: Common,
        page: String,
        raster: RasterArgs,
        graphics: GraphicsChoice,
        legacy_mosaics: bool,
        colours8: bool,
    },
    View {
        common: Common,
        raster: RasterArgs,
        graphics: GraphicsChoice,
        legacy_mosaics: bool,
        colours8: bool,
        back_key: Option<char>,
        forward_key: Option<char>,
    },
    Probe {
        common: Common,
        selections: Vec<String>,
    },
    Render {
        common: Common,
        page: String,
        output: PathBuf,
        raster: RasterArgs,
        image: ImageFormat,
        sequence: SequenceArgs,
    },
    RulesRun {
        table: PathBuf,
        inputs: PathBuf,
        page: String,
        frames: Option<u32>,
        picture: Picture,
        no_sandbox: bool,
    },
    Text {
        common: Common,
        page: String,
        reveal: bool,
        legacy_mosaics: bool,
    },
    Convert {
        common: Common,
        output: PathBuf,
        to: ConvertTarget,
        page: Option<String>,
        picture: ChannelPictureArgs,
    },
    Slice {
        common: Common,
        output: PathBuf,
        preset: String,
        geometry: SliceGeometry,
    },
    Services {
        common: Common,
    },
    ServiceInfo {
        common: Common,
    },
    SandboxTest,
    Fetch {
        address: String,
        no_sandbox: bool,
        allow_local: Option<neoteletext_local_access::AllowList>,
        proxy: Option<String>,
        walk: bool,
        font: bool,
    },
    Contents {
        common: Common,
    },
    Html {
        common: Common,
        address: String,
        public: Vec<String>,
    },
    Check {
        files: Vec<PathBuf>,
        descriptor: Option<PathBuf>,
        no_sandbox: bool,
    },
    WriteText {
        set: Option<String>,
        language: Option<String>,
        level: String,
        page: String,
        input: PathBuf,
        output: PathBuf,
        picture: Option<PictureChoice>,
        to: Option<String>,
        no_sandbox: bool,
    },
    RegisConvert {
        input: PathBuf,
        output: PathBuf,
        max_bytes: Option<usize>,
        report: Option<PathBuf>,
        no_sandbox: bool,
    },
    NaplpsConvert {
        input: PathBuf,
        output: PathBuf,
        crop: bool,
        crop_entry: Option<u8>,
        report: Option<PathBuf>,
        no_sandbox: bool,
    },
    Sound {
        page: String,
        channel: u8,
        gain: u8,
        codec: String,
        handle: u8,
        looped: bool,
        repeat: u8,
        live: bool,
        pace: u32,
        input: PathBuf,
        output: PathBuf,
        no_sandbox: bool,
    },
    #[cfg_attr(not(feature = "keyboard"), expect(dead_code, reason = "read only in a build with `qr`"))]
    Qr {
        text: String,
        page: String,
        row: usize,
        column: usize,
        output: PathBuf,
    },
    #[cfg_attr(not(feature = "keyboard"), expect(dead_code, reason = "read only in a build with `keyboard`"))]
    Keyboard {
        channel: String,
        relay: String,
        pin: bool,
        name: String,
        qr_page: Option<String>,
        qr_output: Option<PathBuf>,
        proxy: Option<String>,
    },
    Font {
        action: FontCommand,
    },
    SoundFile {
        action: SoundFileCommand,
    },
}

/// The commands of a JavaScript page's sound files (neoteletext-common's
/// DEC-7649 items 1 and 2).
#[derive(Debug)]
pub(crate) enum SoundFileCommand {
    Pack {
        output: PathBuf,
        opus: Vec<String>,
        bank: Vec<String>,
        local: Vec<String>,
        events: Vec<String>,
        no_sandbox: bool,
    },
    Stream {
        output: PathBuf,
        label: String,
        input: PathBuf,
        no_sandbox: bool,
    },
    Check {
        file: PathBuf,
        no_sandbox: bool,
    },
}

/// The font commands (REQ-FNT-010).
#[derive(Debug)]
pub(crate) enum FontCommand {
    Convert { input: PathBuf, output: PathBuf, map: Option<PathBuf>, no_sandbox: bool },
    Sets { font: PathBuf, library_line: Option<String>, no_sandbox: bool },
    Library { library: PathBuf, no_sandbox: bool },
}

impl Command {
    /// The command `matches` chose, with its arguments.
    ///
    /// Kept whole, past the source conventions' 80 lines a function: it is
    /// the table of commands, one arm for each, each arm only reading a
    /// command's arguments, and split it would be a table in pieces.
    #[allow(clippy::too_many_lines, reason = "the table of commands, one arm each, as `run` is")]
    fn read(matches: &Matches) -> Self {
        let m = matches;
        let text = |id: &str| m.text(id).unwrap_or_default();
        let path = |id: &str| m.path(id).unwrap_or_default();
        let common = || Common::read(m);
        let no_sandbox = || m.flag("no_sandbox");
        match m.path.as_slice() {
            ["show"] => Self::Show {
                common: common(),
                page: text("page"),
                raster: RasterArgs::read(m),
                graphics: m.choice("graphics", &GraphicsChoice::ALL).unwrap_or(GraphicsChoice::Auto),
                legacy_mosaics: m.flag("legacy_mosaics"),
                colours8: m.flag("colours8"),
            },
            ["view"] => Self::View {
                common: common(),
                raster: RasterArgs::read(m),
                graphics: m.choice("graphics", &GraphicsChoice::ALL).unwrap_or(GraphicsChoice::Auto),
                legacy_mosaics: m.flag("legacy_mosaics"),
                colours8: m.flag("colours8"),
                back_key: m.get("back_key"),
                forward_key: m.get("forward_key"),
            },
            ["probe"] => Self::Probe { common: common(), selections: m.texts("selections") },
            ["render"] => Self::Render {
                common: common(),
                page: text("page"),
                output: path("output"),
                raster: RasterArgs::read(m),
                image: m.choice("image", &ImageFormat::ALL).unwrap_or(ImageFormat::Png),
                sequence: SequenceArgs::read(m),
            },
            ["rules-run"] => Self::RulesRun {
                table: path("table"),
                inputs: path("inputs"),
                page: text("page"),
                frames: m.get("frames"),
                picture: m.choice("picture", &Picture::ALL).unwrap_or(Picture::Teletext),
                no_sandbox: no_sandbox(),
            },
            ["text"] => Self::Text {
                common: common(),
                page: text("page"),
                reveal: m.flag("reveal"),
                legacy_mosaics: m.flag("legacy_mosaics"),
            },
            ["convert"] => Self::Convert {
                common: common(),
                output: path("output"),
                to: m.choice("to", &ConvertTarget::ALL).unwrap_or(ConvertTarget::T42),
                page: m.text("page"),
                picture: ChannelPictureArgs::read(m),
            },
            ["slice"] => Self::Slice {
                common: common(),
                output: path("output"),
                preset: text("preset"),
                geometry: read_geometry(m),
            },
            ["services"] => Self::Services { common: common() },
            ["service-info"] => Self::ServiceInfo { common: common() },
            ["sandbox-test"] => Self::SandboxTest,
            ["fetch"] => Self::Fetch {
                address: text("address"),
                no_sandbox: no_sandbox(),
                allow_local: m.local_access("allow_local"),
                proxy: m.text("proxy"),
                walk: m.flag("walk"),
                font: m.flag("font"),
            },
            ["contents"] => Self::Contents { common: common() },
            ["html"] => Self::Html { common: common(), address: text("address"), public: m.texts("public") },
            ["check"] => {
                Self::Check { files: m.paths("files"), descriptor: m.path("descriptor"), no_sandbox: no_sandbox() }
            }
            ["write-text"] => Self::WriteText {
                set: m.text("set"),
                language: m.text("language"),
                level: text("level"),
                page: text("page"),
                input: path("input"),
                output: path("output"),
                picture: m.choice("picture", &PictureChoice::ALL),
                to: m.text("to"),
                no_sandbox: no_sandbox(),
            },
            ["regis-convert"] => Self::RegisConvert {
                input: path("input"),
                output: path("output"),
                max_bytes: m.get("max_bytes"),
                report: m.path("report"),
                no_sandbox: no_sandbox(),
            },
            ["naplps-convert"] => Self::NaplpsConvert {
                input: path("input"),
                output: path("output"),
                crop: m.flag("crop"),
                crop_entry: m.get("crop_entry"),
                report: m.path("report"),
                no_sandbox: no_sandbox(),
            },
            ["sound"] => Self::Sound {
                page: text("page"),
                channel: m.get("channel").unwrap_or_default(),
                gain: m.get("gain").unwrap_or_default(),
                codec: text("codec"),
                handle: m.get("handle").unwrap_or_default(),
                looped: m.flag("looped"),
                repeat: m.get("repeat").unwrap_or_default(),
                live: m.flag("live"),
                pace: m.get("pace").unwrap_or(crate::commands::PLAYER_PACKETS_PER_SECOND),
                input: path("input"),
                output: path("output"),
                no_sandbox: no_sandbox(),
            },
            ["sound", "pack"] => Self::SoundFile {
                action: SoundFileCommand::Pack {
                    output: path("output"),
                    opus: m.texts("opus"),
                    bank: m.texts("bank"),
                    local: m.texts("local"),
                    events: m.texts("events"),
                    no_sandbox: no_sandbox(),
                },
            },
            ["sound", "stream"] => Self::SoundFile {
                action: SoundFileCommand::Stream {
                    output: path("output"),
                    label: text("label"),
                    input: path("input"),
                    no_sandbox: no_sandbox(),
                },
            },
            ["sound", "check"] => {
                Self::SoundFile { action: SoundFileCommand::Check { file: path("file"), no_sandbox: no_sandbox() } }
            }
            ["qr"] => Self::Qr {
                text: text("text"),
                page: text("page"),
                row: m.get("row").unwrap_or_default(),
                column: m.get("column").unwrap_or_default(),
                output: path("output"),
            },
            ["keyboard"] => Self::Keyboard {
                channel: text("channel"),
                relay: text("relay"),
                pin: m.flag("pin"),
                name: text("name"),
                qr_page: m.text("qr_page"),
                qr_output: m.path("qr_output"),
                proxy: m.text("proxy"),
            },
            ["font", "convert"] => Self::Font {
                action: FontCommand::Convert {
                    input: path("input"),
                    output: path("output"),
                    map: m.path("map"),
                    no_sandbox: no_sandbox(),
                },
            },
            ["font", "sets"] => Self::Font {
                action: FontCommand::Sets {
                    font: path("font"),
                    library_line: m.text("library_line"),
                    no_sandbox: no_sandbox(),
                },
            },
            ["font", "library"] => {
                Self::Font { action: FontCommand::Library { library: path("library"), no_sandbox: no_sandbox() } }
            }
            // `list`, the one command left: the parser gives no other.
            _ => Self::List { common: common() },
        }
    }
}

/// `slice`'s geometry options.
fn read_geometry(matches: &Matches) -> SliceGeometry {
    SliceGeometry {
        sample_rate: matches.get("sample_rate"),
        samples_per_line: matches.get("samples_per_line"),
        sample_size: matches.text("sample_size"),
        lines_per_field: matches.get("lines_per_field"),
        used_lines: matches.read("used_lines", crate::commands::used_lines),
        first_lines: matches.read("first_lines", crate::commands::first_lines),
    }
}

// The specification. Each help text is one paragraph, as help prints it.

const NO_SANDBOX: Arg = Arg::flag("no_sandbox", "no-sandbox", "Run without the operating-system sandbox (REQ-SEC-017)");

/// The default of `--pages`, which [`Common::read`] also falls back on.
const DEFAULT_PAGES: &str = "4096";
const _: () = assert!(decimal(DEFAULT_PAGES) == neoteletext_app::session::DEFAULT_PAGES as u64);

/// The default of `--frame-step`: every tick.
const DEFAULT_FRAME_STEP: u32 = 1;
const _: () = assert!(decimal("1") == DEFAULT_FRAME_STEP as u64);

/// The default of `sound --pace`, which [`Command::read`] also falls back
/// on.
const DEFAULT_PACE: &str = "320";
const _: () = assert!(decimal(DEFAULT_PACE) == crate::commands::PLAYER_PACKETS_PER_SECOND as u64);

/// Table 32's groups of character set designations, 0 to 15 (decision
/// E.4): `--region` names one.
const REGIONS: i64 = 16;

/// A count of ticks of an image sequence, 1 to [`MAX_SEQUENCE_TICKS`].
const TICKS: Value = Value::Integer { min: 1, max: MAX_SEQUENCE_TICKS as i64, max_included: true };

/// The options every command reading an input takes, after the input.
const INPUT_OPTIONS: &[Arg] = &[
    Arg::positional(
        "input",
        "INPUT",
        "Input: a file, `-` for standard input, `zxnet:<name>` for a live feed, or an `http` or \
        `https` address: a folder ending in `/` is a channel, and any other address a service's \
        descriptor. A `neottx://` link opens the address it wraps",
    ),
    Arg::option("format", "format", "FORMAT", "Input format, overriding detection")
        .value(Value::Choices(&FormatChoice::CHOICES)),
    Arg::option("profile", "profile", "PROFILE", "Compatibility profile").default("en300706"),
    Arg::option("pid", "pid", "PID", "Transport stream packet identifier of the teletext stream to use")
        .value(Value::U16),
    Arg::option("program", "program", "PROGRAM", "Transport stream programme whose first teletext stream to use")
        .value(Value::U16),
    Arg::option(
        "duration",
        "duration",
        "DURATION",
        "Seconds to collect pages from a live feed before acting (REQ-CLI-002): 20, or 600 with \
        `--walk`",
    )
    .value(Value::Natural),
    Arg::flag(
        "walk",
        "walk",
        "Walk a zxnet feed's whole service, page by page, at the feed's own pace (REQ-186, DEC-2456)",
    ),
    Arg::option("pages", "pages", "PAGES", "Pages and sub-pages to keep in memory")
        .default(DEFAULT_PAGES)
        .value(Value::Size),
    Arg::option(
        "region",
        "region",
        "REGION",
        "Character set region, the Table 32 group 0 to 15 (decision E.4). By default it follows the \
        language a transport stream declares",
    )
    .value(Value::Integer { min: 0, max: REGIONS, max_included: false }),
    Arg::option("parity", "parity", "PARITY", "Parity failure policy (decision E.8)")
        .value(Value::Choices(&ParityChoice::CHOICES)),
    Arg::option("level", "level", "LEVEL", "Presentation level, overriding the profile's (REQ-CLI-007)")
        .value(Value::Choices(&LevelChoice::CHOICES)),
    Arg::flag("no_rounding", "no-rounding", "Turn character rounding off (REQ-RND-012)"),
    Arg::flag("single_start_box", "single-start-box", "Accept a single Start Box (decision E.17)"),
    Arg::option(
        "variant",
        "variant",
        "LETTER",
        "The SAA5246A's national option ROM variant, E, H, T, J, K, L, I or S: C12 to C14 then choose \
        among its sets alone (REQ-PRF-003). The saa5246a profile's is E",
    )
    .value(Value::Check(|text| parse_rom_variant(text).map(|_| ()))),
    Arg::option(
        "colours",
        "colours",
        "COLOURS",
        "Your own colours in place of Table 30's, before any page redefines them (REQ-RND-005): up to \
        32 colours separated by commas, each three hexadecimal digits of red, green and blue, \
        replacing the Colour Map from entry 0; the first eight are the Level 1 colours, and entry 8 \
        stays transparent. For example `000,F00,0F0,FF0,00F,F0F,0FF,CCC`",
    )
    .value(Value::Check(|text| colour_map(text).map(|_| ()))),
    Arg::flag(
        "dump_repeated_rows",
        "dump-repeated-rows",
        "In a screen dump, leave out a row that repeats the double-height row above it, as the BBC \
        Microcomputer's dumps hold it (REQ-INP-017)",
    ),
    Arg::flag(
        "verbose",
        "verbose",
        "Print diagnostics; with -vv the state machine trace (REQ-FSM-010), and with -vvv each cell's \
        step of the row attribute machine as well",
    )
    .counted()
    .short('v'),
    NO_SANDBOX,
    Arg::option(
        "allow_local",
        "allow-local",
        "ITEMS",
        "Allow a web service on this computer or the local network: all, localhost, an address such as \
        127.0.0.1 or a range such as 192.168.1.0/24, comma-separated (REQ-SEC-006 is otherwise strict)",
    )
    .many()
    .value(Value::LocalAccess),
    PROXY,
];

const PROXY: Arg = Arg::option(
    "proxy",
    "proxy",
    "URL",
    "Make every connection through this proxy: http://host:port or socks5://host:port \
    (REQ-WEB-032)",
);

const RASTER: &[Arg] = &[
    Arg::option("scale", "scale", "SCALE", "Whole-number scale factor; 0 fits the terminal")
        .default("0")
        .value(Value::Size),
    Arg::flag("aspect", "aspect", "Stretch height by 1.2 for 4:3 proportions (REQ-RND-004)"),
    REVEAL,
    Arg::option(
        "font",
        "font",
        "FONT",
        "Draw text in this loaded font, a 12 x 10 or 12 x 20 BDF file (REQ-FNT-002, REQ-FNT-008), \
        instead of the compiled font: a file, or an `http` or `https` address, which needs \
        `--font-sha256` and is fetched by the confined fetcher process (REQ-FNT-003)",
    )
    .value(Value::Path),
    Arg::option(
        "font_sha256",
        "font-sha256",
        "HEX",
        "The SHA-256 the `--font` file must have, as a font library's index gives it (REQ-FNT-003, \
        REQ-FNT-004): a file with any other is refused",
    )
    .requires(&["font"]),
    Arg::option(
        "regis_font",
        "regis-font",
        "FILE",
        "For a ReGIS picture: alphabet 0 in this ReGIS font file (the text form `regis::Font::parse` \
        reads) instead of the VT340 font compiled in (renderer parity PAR-7)",
    )
    .value(Value::Path),
    Arg::option(
        "naplps_font",
        "naplps-font",
        "FILE",
        "For a NAPLPS picture: this stroke font file instead of the one compiled in (PAR-7)",
    )
    .value(Value::Path),
];

const REVEAL: Arg = Arg::flag("reveal", "reveal", "Show concealed text");

/// How `show` and `view` write a page to the terminal.
const DISPLAY: &[Arg] = &[
    Arg::option("graphics", "graphics", "GRAPHICS", "Graphics protocol")
        .default("auto")
        .value(Value::Choices(&GraphicsChoice::CHOICES)),
    LEGACY_MOSAICS,
    Arg::flag("colours8", "colours8", "Use 8 colours instead of 24-bit colour"),
];

const LEGACY_MOSAICS: Arg = Arg::flag(
    "legacy_mosaics",
    "legacy-mosaics",
    "Write separated mosaics with contiguous characters, for older fonts",
);

const PAGE_OR_ALL: Arg = Arg::positional("page", "PAGE", "Page, e.g. 100, 100/0003, or `all`");

const SEQUENCE: &[Arg] = &[
    Arg::option(
        "frames",
        "frames",
        "TICKS",
        "Play the page for this many ticks of a sixtieth of a second, 1 to 36000, from tick 0, and \
        write a sequence of images: each is named with -NNNNN, its tick in five digits, before the \
        output's extension",
    )
    .value(TICKS),
    Arg::option("frame_step", "frame-step", "K", "Write an image every this many ticks, and always the last")
        .default("1")
        .value(Value::Integer { min: 1, max: Value::U32_MAX, max_included: true })
        .requires(&["frames"]),
    Arg::option(
        "script",
        "script",
        "FILE",
        "A text file of timed operations, one a line, `<tick> <operation>` in ascending tick: `move`, \
        `show`, `hide`, `look`, `order`, `frame`, `cycle`, `stop_cycle` and `reset` on a sprite's \
        number (or `control:<n>`), and `record <ANIMATE|SPRITES|FRAME> <hexadecimal body>`. `-` \
        reads standard input",
    )
    .value(Value::Path)
    .requires(&["frames"]),
];

const CHANNEL_PICTURE: &[Arg] = &[
    Arg::option("regis", "regis", "FILE", "A ReGIS file to carry as the sub-page's picture")
        .value(Value::Path)
        .conflicts(&["naplps"]),
    Arg::option("naplps", "naplps", "FILE", "A NAPLPS file to carry as the sub-page's picture").value(Value::Path),
    Arg::option(
        "objects",
        "objects",
        "FILE",
        "A NAPLPS picture's objects: the JSON of the program protocol's `naplps_objects` message \
        without `type`, `connections`, `page` and `sub` (`{\"objects\": [...], \"title\": \"...\"}`)",
    )
    .value(Value::Path)
    .requires(&["naplps"]),
    Arg::option(
        "links",
        "links",
        "FILE",
        "The picture's links: a JSON array as `regis_links` and `naplps_links` give theirs, each \
        `{\"drawing\": n, \"target\": \"200\"}` or `{\"object\": n, \"target\": \"200\"}`",
    )
    .value(Value::Path),
    Arg::option("cursor", "cursor", "N", "The drawing or object that is the picture's cursor, 0 for none")
        .value(Value::U16),
];

const SLICE_GEOMETRY: &[Arg] = &[
    Arg::option("sample_rate", "sample-rate", "HZ", "Sample rate in hertz").value(Value::U32),
    Arg::option("samples_per_line", "samples-per-line", "N", "Samples in each line of the file").value(Value::Size),
    Arg::option(
        "sample_size",
        "sample-size",
        "BITS",
        "Bits in each sample: 8, or 16 as two bytes least significant first",
    )
    .value(Value::Choices(&[Choice::plain("8"), Choice::plain("16")])),
    Arg::option("lines_per_field", "lines-per-field", "N", "Lines in each field of the file").value(Value::Size),
    Arg::option(
        "used_lines",
        "used-lines",
        "FIRST-LAST",
        "The lines of each field that are sliced, counted from 0: FIRST-LAST",
    )
    .value(Value::Check(|text| crate::commands::used_lines(text).map(|_| ()))),
    Arg::option("first_lines", "first-lines", "A,B", "The television line number of the first line of each field: A,B")
        .value(Value::Check(|text| crate::commands::first_lines(text).map(|_| ()))),
];

const LIST: Spec =
    Spec::new("list", "List the pages and sub-pages found, with counts and error statistics", &[INPUT_OPTIONS]);

const SHOW: Spec = Spec::new(
    "show",
    "Display one page in the terminal",
    &[INPUT_OPTIONS, &[Arg::positional("page", "PAGE", "Page, e.g. 100 or 100/0003")], RASTER, DISPLAY],
);

const VIEW: Spec = Spec::new(
    "view",
    "Browse pages interactively in the terminal",
    &[
        INPUT_OPTIONS,
        RASTER,
        DISPLAY,
        &[
            Arg::option(
                "back_key",
                "back-key",
                "KEY",
                "A key that goes Back, as a remote control's configurable key; one character the viewer does \
                not already use",
            )
            .value(Value::Char),
            Arg::option("forward_key", "forward-key", "KEY", "A key that goes Forward, as `--back-key` goes Back")
                .value(Value::Char),
        ],
    ],
);

const PROBE: Spec = Spec::new(
    "probe",
    "Open a channel as a receiver does and report how it answers: the entry file, the handshake, \
    the input protocol and how each sample selection ended. The exit status is non-zero on a \
    fault",
    &[
        INPUT_OPTIONS,
        &[Arg::option(
            "selections",
            "select",
            "SELECTIONS",
            "A place to select after the channel's own, such as 302 or 302/0002?a=1; give it more than \
            once for several",
        )
        .many()],
    ],
);

const RENDER: Spec = Spec::new(
    "render",
    "Write one page, or all, as image files",
    &[
        INPUT_OPTIONS,
        &[
            PAGE_OR_ALL,
            Arg::option("output", "output", "OUTPUT", "Output file, or directory for `all`")
                .short('o')
                .required()
                .value(Value::Path),
        ],
        RASTER,
        &[Arg::option("image", "image", "IMAGE", "Image format")
            .default("png")
            .value(Value::Choices(&ImageFormat::CHOICES))],
        SEQUENCE,
    ],
);

const RULES_RUN: Spec = Spec::new(
    "rules-run",
    "Evaluate a page rule table against timed inputs, and write the animation operations its \
    groups' commands make as the script of an image sequence (`render --frames --script`, and \
    the ReGIS and NAPLPS renderers' programs); reports and every other command are written as \
    comment lines",
    &[&[
        Arg::positional(
            "table",
            "TABLE",
            "The table: the program protocol's `rules` message as JSON, or the table's image as bytes or \
            as hexadecimal text",
        )
        .value(Value::Path),
        Arg::positional(
            "inputs",
            "INPUTS",
            "The inputs, one a line in ascending tick: `<tick> key down|up char|name|physical <key>`, \
            `<tick> pointer <x> <y> <buttons>`, `<tick> level <audio channel> <0-255>`, `<tick> \
            rectangle <n> <x> <y> <width> <height>` (an object's bounding rectangle), `<tick> cue <audio \
            channel> <n>`, `<tick> painted page` or `<tick> painted object <n>` (a painting finished) \
            and `<tick> command <record type> <hexadecimal body>` (a record the server sends directly)",
        )
        .value(Value::Path),
        Arg::option(
            "page",
            "page",
            "PAGE",
            "The page an image is the table of, e.g. 101 or 101/0001: the image holds neither its page \
            nor its sub-code. A `rules` message names its own",
        )
        .default("100"),
        Arg::option(
            "frames",
            "frames",
            "TICKS",
            "Evaluate this many ticks from tick 0; by default, to the tick after the last input",
        )
        .value(TICKS),
        Arg::option(
            "picture",
            "picture",
            "PICTURE",
            "Whose picture the page is: its size, and the pixels of one unit of an object's position",
        )
        .default("teletext")
        .value(Value::Choices(&Picture::CHOICES)),
        NO_SANDBOX,
    ]],
);

const TEXT: Spec = Spec::new(
    "text",
    "Write one page, or all, as UTF-8 text",
    &[INPUT_OPTIONS, &[PAGE_OR_ALL, REVEAL, LEGACY_MOSAICS]],
);

const CONVERT: Spec = Spec::new(
    "convert",
    "Convert between formats",
    &[
        INPUT_OPTIONS,
        &[
            Arg::option("output", "output", "OUTPUT", "Output file; for `--to channel`, the channel's folder")
                .short('o')
                .required()
                .value(Value::Path),
            Arg::option("to", "to", "TO", "Output format").required().value(Value::Choices(&ConvertTarget::CHOICES)),
            Arg::option("page", "page", "PAGE", "Only this magazine and page, e.g. 100"),
        ],
        CHANNEL_PICTURE,
    ],
);

const SLICE: Spec = Spec::new(
    "slice",
    "Convert raw sampled video to T42 with quality statistics",
    &[
        INPUT_OPTIONS,
        &[
            Arg::option("output", "output", "OUTPUT", "Output T42 file").short('o').required().value(Value::Path),
            Arg::option("preset", "preset", "PRESET", "Capture geometry preset").default("bt8x8"),
        ],
        SLICE_GEOMETRY,
    ],
);

const SERVICES: Spec = Spec::new(
    "services",
    "List the teletext streams, languages and subtitle pages of a transport stream",
    &[INPUT_OPTIONS],
);

const SERVICE_INFO: Spec =
    Spec::new("service-info", "Print the broadcast service data of packet 8/30", &[INPUT_OPTIONS]);

const SANDBOX_TEST: Spec = Spec::new(
    "sandbox-test",
    "Apply the sandbox, then try to open a file, start a program and open a network connection; \
    all three must fail (REQ-SEC-017 verification)",
    &[],
)
.hidden();

const FETCH: Spec = Spec::new(
    "fetch",
    "The fetcher process of live mode (REQ-SEC-018); started by `view`",
    &[&[
        Arg::positional("address", "ADDRESS", "The live source"),
        Arg::flag("no_sandbox", "no-sandbox", "Run without the sandbox"),
        Arg::option("allow_local", "allow-local", "ALLOW_LOCAL", "Local-network addresses allowed")
            .many()
            .value(Value::LocalAccess),
        Arg::option("proxy", "proxy", "PROXY", "The proxy"),
        Arg::flag("walk", "walk", "Walk a live feed's whole service (REQ-186)"),
        Arg::flag(
            "font",
            "font",
            "Fetch the font file at the address, send it and end (REQ-123); started by `render --font \
            ADDRESS`",
        )
        .conflicts(&["walk"]),
    ]],
)
.hidden();

const CONTENTS: Spec = Spec::new(
    "contents",
    "Write a channel's contents.txt, to standard output, from a folder of page files \
    (REQ-CLI-008)",
    &[INPUT_OPTIONS],
);

const HTML: Spec = Spec::new(
    "html",
    "Write a static channel's pages for a web browser into its folder: `index.html`, and \
    `NNN/index.html` for each page. A page shows nothing of itself unless `--public` names it",
    &[
        INPUT_OPTIONS,
        &[
            Arg::option(
                "address",
                "address",
                "ADDRESS",
                "The channel's address on the web, ending in `/`: what the \"Open in NeoTeletext\" links name",
            )
            .required(),
            Arg::option(
                "public",
                "public",
                "PUBLIC",
                "A page to show the web: its title, its picture, and its text hidden and declared for search \
                engines, all readable by anyone. Give it once for each page",
            )
            .many(),
        ],
    ],
);

const CHECK: Spec = Spec::new(
    "check",
    "Check TTI page files for authoring problems",
    &[&[
        Arg::positionals(
            "files",
            "FILES",
            "TTI files, or ReGIS (`.regis`) and NAPLPS (`.naplps`, `.nap`) pictures, checked as the \
            server checks them (PAR-7)",
        )
        .value(Value::Path),
        Arg::option(
            "descriptor",
            "descriptor",
            "DESCRIPTOR",
            "A channel's `channel.ttx`, or a service's descriptor, to resolve link targets against",
        )
        .value(Value::Path),
        NO_SANDBOX,
    ]],
);

const WRITE_TEXT: Spec = Spec::new(
    "write-text",
    "Write a TTI page from a UTF-8 text file in one of neoteletext's own character sets \
    (REQ-CLI-010, REQ-CHR-012)",
    &[&[
        Arg::option(
            "set",
            "set",
            "SET",
            "The set: english, german, swedish-finnish-hungarian, italian, french, portuguese-spanish, \
            czech-slovak, polish, turkish, serbian-croatian-slovenian, romanian, estonian, \
            lettish-lithuanian, cyrillic-serbian-croatian, russian-bulgarian, cyrillic-ukrainian, greek, \
            hebrew, arabic-table44, hausa-fula, west-african, ewe, kabyle-tamazight, azerbaijani, \
            kanuri-mossi, igbo, vietnamese, ukrainian, belarusian, macedonian, serbian, \
            kyrgyz-mongolian, tatar, tajik, georgian, armenian, tifinagh, persian, urdu, pashto, sindhi, \
            sorani, uyghur, balochi, arabic, japanese-romaji, hiragana or katakana",
        )
        .required_unless(&["language"])
        .conflicts(&["language"]),
        Arg::option(
            "language",
            "language",
            "LANGUAGE",
            "The language instead of a set, as a BCP 47 tag such as ru, sr-Latn or ja-Latn, from the \
            engine's table of languages (REQ-2181)",
        ),
        Arg::option(
            "level",
            "level",
            "LEVEL",
            "The presentation level the page is written for: neoteletext (NeoTeletext's own receivers, \
            with row set triplets) or 3.5 (Level 3.5 and below, the standard's means only) (REQ-2151)",
        )
        .default("neoteletext")
        .value(Value::Choices(&[Choice::plain("neoteletext"), Choice::plain("3.5")])),
        Arg::option("page", "page", "PAGE", "The page number, 100 to 8FF").required(),
        Arg::positional("input", "INPUT", "The UTF-8 text").value(Value::Path),
        Arg::positional("output", "OUTPUT", "The TTI file to write, or with `--picture` the picture file")
            .value(Value::Path),
        Arg::option(
            "picture",
            "picture",
            "PICTURE",
            "Write a ReGIS or NAPLPS picture of the text instead of a TTI page, each line wrapped as for a \
            page, in `--language`'s provided set, on the picture's rows 0 to 26: 60 columns of ReGIS or \
            80 of NAPLPS (renderer parity PAR-10; DEC-7716 item 4, DEC-7792 item 9)",
        )
        .value(Value::Choices(&PictureChoice::CHOICES))
        .conflicts(&["set"]),
        Arg::option(
            "to",
            "to",
            "TO",
            "With `--picture`, write a static channel's sub-page instead of a picture file: OUTPUT is the \
            channel's folder, and `--page` names the page and sub-code, e.g. 200/0001 (PAR-10, PAR-8)",
        )
        .value(Value::Choices(&[Choice::plain("channel")]))
        .requires(&["picture"]),
        NO_SANDBOX,
    ]],
);

const CONVERT_REPORT: Arg = Arg::option(
    "report",
    "report",
    "FILE",
    "Write the report here, one `name: value` line each, converted or refused; without it the report \
    goes to standard output",
)
.value(Value::Path);

const REGIS_CONVERT: Spec = Spec::new(
    "regis-convert",
    "Convert a ReGIS picture drawn for the VT340's 800 by 480 screen to the 960 by 540 screen, by \
    the ReGIS renderer's own conversion (DEC-7789, DEC-7792 items 1 to 6): a picture file, or a \
    `.t42` file whose REGIS records of the retired type 14 become type 40",
    &[&[
        Arg::option(
            "max_bytes",
            "max-bytes",
            "N",
            "Refuse a result longer than this many bytes: at most, and by default, the largest source \
            read, as the ReGIS renderer's own conversion bounds it; a `.t42` file's records are held as \
            well to the largest picture stream a channel carries (PAR-8)",
        )
        .value(Value::Integer { min: 1, max: MAX_STREAM_OPTION, max_included: true }),
        CONVERT_REPORT,
        Arg::positional("input", "INPUT", "The picture, or a `.t42` file").value(Value::Path),
        Arg::positional("output", "OUTPUT", "The converted picture or `.t42` file, written only when converted")
            .value(Value::Path),
        NO_SANDBOX,
    ]],
);

const NAPLPS_CONVERT: Spec = Spec::new(
    "naplps-convert",
    "Convert a NAPLPS picture drawn on the unit screen as PP3 showed it to the 960 by 540 raster, by \
    the NAPLPS renderer's own conversion, and verify it by drawing both (DEC-7715, DEC-7716 item \
    15): a picture file, or a `.t42` file whose NAPLPS records of the retired type 17 become type \
    38. A file carrying NAPLPS objects of the retired type 25 is refused: they are given again on \
    the 960 by 540 raster",
    &[&[
        Arg::flag(
            "crop",
            "crop",
            "Paint the side bands in the page's background after everything the picture draws, for a \
            picture whose composition ends at the old screen's edge",
        )
        .conflicts(&["crop_entry"]),
        Arg::option(
            "crop_entry",
            "crop-entry",
            "N",
            "Paint the side bands in this colour-map entry instead, for a picture whose cleared \
            background PP3 never showed",
        )
        .value(Value::U8),
        CONVERT_REPORT,
        Arg::positional("input", "INPUT", "The picture, or a `.t42` file").value(Value::Path),
        Arg::positional("output", "OUTPUT", "The converted picture or `.t42` file, written only when converted")
            .value(Value::Path),
        NO_SANDBOX,
    ]],
);
/// `--max-bytes`'s largest value, the bound itself, which fits the
/// parser's integers.
#[allow(
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    reason = "a const cast of 16,777,216, which the assertion below shows fits"
)]
const MAX_STREAM_OPTION: i64 = MAX_REGIS_SOURCE_BYTES as i64;
const _: () = assert!(MAX_STREAM_OPTION > 0 && MAX_STREAM_OPTION as u64 == MAX_REGIS_SOURCE_BYTES as u64);

const SOUND: Spec = Spec::new(
    "sound",
    "Write a sound as the audio profile's broadcast packets, with the command that plays it on a \
    page (REQ-CLI-011, area AUD)",
    &[&[
        Arg::option("page", "page", "PAGE", "The page the sound belongs to, 100 to 8FF").required(),
        Arg::option("channel", "channel", "CHANNEL", "The channel, 0 to 3").default("0").value(Value::U8),
        Arg::option("gain", "gain", "GAIN", "The gain, 0 to 100 per cent").default("80").value(Value::U8),
        Arg::option(
            "codec",
            "codec",
            "CODEC",
            "`ima` (IMA ADPCM, a quarter of the size) or `pcm`, from a WAVE file; or `opus`, an encoder's \
            packets from an Ogg Opus file",
        )
        .default("ima"),
        Arg::option("handle", "handle", "HANDLE", "The sound's handle, 0 to 255").default("1").value(Value::U8),
        Arg::flag("looped", "loop", "Repeat the sound until a later command stops it"),
        Arg::option(
            "repeat",
            "repeat",
            "REPEAT",
            "Times the whole sequence is written, as a carousel repeats it. With `--live`, times the \
            sound is sent, one run after another",
        )
        .default("1")
        .value(Value::U8),
        Arg::flag(
            "live",
            "live",
            "Send the sound live (REQ-AUD-014): block by block, at the pace a player reads the file, \
            between repeats of the latest record",
        ),
        Arg::option("pace", "pace", "PACE", "With `--live`, the packets a second the file is played at")
            .default(DEFAULT_PACE)
            .value(Value::U32),
        Arg::positional(
            "input",
            "INPUT",
            "A WAVE file of 16-bit PCM at one of the profile's rates, or with `--codec opus` an Ogg Opus \
            file of the profile: mono, 20 ms constant-rate packets of 1 to 160 bytes",
        )
        .value(Value::Path),
        Arg::positional("output", "OUTPUT", "The T42 file to write").value(Value::Path),
        NO_SANDBOX,
    ]],
)
.with_subcommands(&[SOUND_PACK, SOUND_STREAM, SOUND_CHECK]);

const SOUND_PACK: Spec = Spec::new(
    "pack",
    "Write a sound file, the `.ttau` file of labelled sounds a JavaScript page loads by its name \
    (neoteletext-common's DEC-7649 item 1): banks first, then local sounds, then event sounds, then Opus sounds, each \
    checked as a browser reads it",
    &[&[
        Arg::positional("output", "OUTPUT", "The sound file to write, NAME.ttau").value(Value::Path),
        Arg::option(
            "opus",
            "opus",
            "LABEL=FILE",
            "An Opus sound named LABEL from an encoder's Ogg Opus file of the profile: mono, 20 ms \
            constant-rate packets of 1 to 160 bytes",
        )
        .many(),
        Arg::option(
            "bank",
            "bank",
            "LABEL=FAMILY,FILE",
            "A bank named LABEL for FAMILY (synth7, synth106, synthd, synth53, synth8, synth80, synth303 or synth808; \
            a variant's name, synth60, synth52 or synth51, gives its family's), its image in the family's \
            form from FILE (MIDI-55, MIDI-56)",
        )
        .many(),
        Arg::option(
            "local",
            "local",
            "LABEL=FAMILY,BANK[+BANK...],FILE",
            "A local sound named LABEL of FAMILY (RULE-60), or of the variant synth60, synth52 or synth51 \
            (MIDI-48), naming the banks labelled BANK, its setup an event list from FILE with every event \
            at tick 0; or an effect, LABEL=EFFECT,FILE (tapeecho, hallreverb, bandvocoder or graphicequaliser), which names \
            no bank (effects.md)",
        )
        .many(),
        Arg::option(
            "events",
            "events",
            "LABEL=FAMILY,BANK[+BANK...],FILE",
            "A stored event sound named LABEL of FAMILY or a variant, naming the banks labelled BANK, from \
            FILE: a JSON object of the server protocol's `length` and `music` (`{\"form\": \"events\", \
            \"events\": [...]}`), its channel events, not system exclusive, raw, patch or parameter events \
            or a MIDI file (DEC-7682 item 2)",
        )
        .many(),
        NO_SANDBOX,
    ]],
);

const SOUND_STREAM: Spec = Spec::new(
    "stream",
    "Write a stream file, the `.ttau` file of one long sound a JavaScript page streams by its name \
    (neoteletext-common's DEC-7649 item 2): a live Opus sound with its length, then records of one \
    length a browser seeks by",
    &[&[
        Arg::positional("output", "OUTPUT", "The stream file to write, NAME.ttau").value(Value::Path),
        Arg::option("label", "label", "TEXT", "The stream's label, which a script names it by").required(),
        Arg::positional(
            "input",
            "INPUT",
            "An encoder's Ogg Opus file of the profile: mono, 20 ms constant-rate packets of 1 to 160 bytes",
        )
        .value(Value::Path),
        NO_SANDBOX,
    ]],
);

const SOUND_CHECK: Spec = Spec::new(
    "check",
    "Check a sound file or a stream file as a browser reads it (neoteletext-common's DEC-7649), and \
    list each sound's label, codec, length and bytes",
    &[&[Arg::positional("file", "FILE", "The `.ttau` file to check").value(Value::Path), NO_SANDBOX]],
);

const QR: Spec = Spec::new(
    "qr",
    "Write text, such as a qrkeyboard join address, as a QR code in a TTI page's mosaics \
    (REQ-CLI-012)",
    &[&[
        Arg::positional("text", "TEXT", "The text"),
        Arg::option("page", "page", "PAGE", "The page, 100 to 8FF").required(),
        Arg::option("row", "row", "ROW", "The first row of the code").default("2").value(Value::Size),
        Arg::option("column", "column", "COLUMN", "The column the code starts at").default("0").value(Value::Size),
        Arg::positional("output", "OUTPUT", "The TTI file to write").value(Value::Path),
    ]],
);

const KEYBOARD: Spec = Spec::new(
    "keyboard",
    "Make a phone the keyboard of a channel that takes input, through qrkeyboard's relay: the \
    phone's keys go to the channel's push WebSocket as key records, as a browser would send them \
    (REQ-CLI-013). It holds the network",
    &[&[
        Arg::positional("channel", "CHANNEL", "The channel's push WebSocket, `ws://` or `wss://`"),
        Arg::option("relay", "relay", "RELAY", "The qrkeyboard relay").default("https://qrkeyboard.com"),
        Arg::flag("pin", "pin", "Pair with a PIN shown here, rather than a key in the QR"),
        Arg::option("name", "name", "NAME", "The name the phone shows").default("neottx"),
        Arg::option("qr_page", "qr-page", "QR_PAGE", "Also write the QR as this page, for the channel to show")
            .requires(&["qr_output"]),
        Arg::option("qr_output", "qr-output", "QR_OUTPUT", "The TTI file of that page")
            .value(Value::Path)
            .requires(&["qr_page"]),
        PROXY,
    ]],
);

const FONT_CONVERT: Spec = Spec::new(
    "convert",
    "Convert a BDF font of another cell size to the 12 x 10 form, only where the conversion is \
    exact: 5 x 10 and 6 x 10 with every pixel doubled in width, 5 x 9 and 6 x 9 the same below a \
    blank line, and 12 x 20 with identical line pairs halved",
    &[&[
        Arg::positional("input", "INPUT", "The source font").value(Value::Path),
        Arg::positional("output", "OUTPUT", "The 12 x 10 font to write").value(Value::Path),
        Arg::option(
            "map",
            "map",
            "MAP",
            "For a font not in ISO10646: one `code<TAB>U+XXXX` line per character, the code as the font's \
            ENCODING writes it",
        )
        .value(Value::Path),
        NO_SANDBOX,
    ]],
);

const FONT_SETS: Spec = Spec::new(
    "sets",
    "Report the character sets a loaded font conforms for (REQ-FNT-011): for each set, whether it \
    conforms, the positions it draws, the SAA5050 cell profile, and the first rule that fails",
    &[&[
        Arg::positional("font", "FONT", "The loaded font, 12 x 10 or 12 x 20").value(Value::Path),
        Arg::option(
            "library_line",
            "library-line",
            "NAME",
            "Print only the font library's `c` line (REQ-FNT-004) for the font under this file name",
        ),
        NO_SANDBOX,
    ]],
);

const FONT_LIBRARY: Spec = Spec::new(
    "library",
    "List a font library's fonts by title, with their SHA-256 and the sets their `c` lines state, \
    from its index (REQ-FNT-004); no font is read or fetched",
    &[&[
        Arg::positional("library", "LIBRARY", "The library's folder, or its `fonts.txt`").value(Value::Path),
        NO_SANDBOX,
    ]],
);

const FONT: Spec = Spec::group("font", "Work with loaded fonts (area FNT)", &[FONT_CONVERT, FONT_SETS, FONT_LIBRARY]);

/// The program and its commands, in the order help lists them.
pub(crate) static NEOTTX: Spec = Spec::group(
    "neottx",
    "neoteletext: a software teletext receiver (ETSI EN 300 706 Levels 1.0, 1.5, 2.5 and 3.5)",
    &[
        LIST,
        SHOW,
        VIEW,
        PROBE,
        RENDER,
        RULES_RUN,
        TEXT,
        CONVERT,
        SLICE,
        SERVICES,
        SERVICE_INFO,
        SANDBOX_TEST,
        FETCH,
        CONTENTS,
        HTML,
        CHECK,
        WRITE_TEXT,
        REGIS_CONVERT,
        NAPLPS_CONVERT,
        SOUND,
        QR,
        KEYBOARD,
        FONT,
    ],
)
.version(env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod tests;

/// The user's colours of `--colours` (REQ-RND-005): the entries of Table
/// 30's Colour Map with the first replaced by the list's.
fn colour_map(text: &str) -> Result<[Rgb12; COLOUR_MAP_ENTRIES], String> {
    let mut map = ColourMap::DEFAULT;
    let mut given = 0usize;
    for (entry, colour) in map.entries.iter_mut().zip(text.split(',')) {
        *entry = parse_rgb12(colour.trim())
            .ok_or_else(|| format!("{colour:?} is not three hexadecimal digits of red, green and blue"))?;
        given = given.saturating_add(1);
    }
    if text.split(',').count() > given {
        return Err(format!("at most {} colours, one for each Colour Map entry", map.entries.len()));
    }
    // Table 30: CLUT 1 entry 0 is transparent whatever is given.
    if let Some(entry) = map.entries.get_mut(usize::from(COLOUR_TRANSPARENT)) {
        *entry = ColourMap::DEFAULT.entry(COLOUR_TRANSPARENT);
    }
    Ok(map.entries)
}

/// A 12-bit colour written as three hexadecimal digits, red first.
fn parse_rgb12(text: &str) -> Option<Rgb12> {
    let mut digits = text.chars().map(|digit| digit.to_digit(16).and_then(|value| u8::try_from(value).ok()));
    let colour = Rgb12::new(digits.next()??, digits.next()??, digits.next()??);
    digits.next().is_none().then_some(colour)
}

/// A ROM variant named by its datasheet letter (REQ-PRF-003).
fn parse_rom_variant(text: &str) -> Result<RomVariant, String> {
    let mut letters = text.chars();
    match (letters.next().and_then(RomVariant::from_letter), letters.next()) {
        (Some(variant), None) => Ok(variant),
        _ => Err("expected one of E, H, T, J, K, L, I or S".to_owned()),
    }
}
