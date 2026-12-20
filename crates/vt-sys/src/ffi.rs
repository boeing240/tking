//! Raw declarations for the subset of the libghostty-vt C API that `tking`
//! uses, mirroring `vendor/build/libghostty-vt/include/ghostty/vt/*.h` for
//! version 1.1.0.
//!
//! The C ABI is stable from 1.0, but every enum below carries an explicit
//! numeric value copied from the 1.1.0 headers; re-check them when the pin in
//! `vendor/versions.toml` moves.
//!
//! Nothing here is safe to call directly. Use the safe wrappers.

#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]

use core::ffi::{c_char, c_int, c_void};

/// Opaque terminal handle (`struct GhosttyTerminalImpl*`).
pub type GhosttyTerminal = *mut c_void;
/// Opaque render state handle.
pub type GhosttyRenderState = *mut c_void;
/// Opaque render-state row iterator handle.
pub type GhosttyRenderStateRowIterator = *mut c_void;
/// Opaque render-state row cells handle.
pub type GhosttyRenderStateRowCells = *mut c_void;
/// Opaque render-state image iterator handle.
pub type GhosttyRenderStateImageIterator = *mut c_void;
/// Opaque Kitty graphics storage handle.
pub type GhosttyKittyGraphics = *mut c_void;
/// Opaque Kitty graphics image handle.
pub type GhosttyKittyGraphicsImage = *mut c_void;

/// Packed cell value.
pub type GhosttyCell = u64;

/// Result codes. Success is 0, every error is negative.
pub type GhosttyResult = c_int;

pub const GHOSTTY_SUCCESS: GhosttyResult = 0;
pub const GHOSTTY_OUT_OF_MEMORY: GhosttyResult = -1;
pub const GHOSTTY_INVALID_VALUE: GhosttyResult = -2;
pub const GHOSTTY_OUT_OF_SPACE: GhosttyResult = -3;
pub const GHOSTTY_NO_VALUE: GhosttyResult = -4;
pub const GHOSTTY_IO_ERROR: GhosttyResult = -5;
pub const GHOSTTY_LIMIT_EXCEEDED: GhosttyResult = -6;
pub const GHOSTTY_REJECTED: GhosttyResult = -7;
pub const GHOSTTY_UNSUPPORTED: GhosttyResult = -8;

/// Terminal options (`GhosttyTerminalOption`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyTerminalOption {
    Invalid = 0,
    Userdata = 1,
    WritePty = 2,
    Bell = 3,
    Enquiry = 4,
    Xtversion = 5,
    TitleChanged = 6,
    Size = 7,
    ColorScheme = 8,
    DeviceAttributes = 9,
    Title = 10,
    Pwd = 11,
    ColorForeground = 12,
    ColorBackground = 13,
    ColorCursor = 14,
    ColorPalette = 15,
    KittyImageStorageLimit = 16,
    KittyImageMediumFile = 17,
    KittyImageMediumTempFile = 18,
    KittyImageMediumSharedMem = 19,
    ApcMaxBytes = 20,
    ApcMaxBytesKitty = 21,
    Selection = 22,
    DefaultCursorStyle = 23,
    DefaultCursorBlink = 24,
    GlyphProtocol = 25,
    PwdChanged = 26,
    ClipboardWrite = 27,
    ScrollbackMaxBytes = 28,
    ScrollbackMaxLines = 29,
    DesktopNotification = 30,
    ProgressReport = 31,
    ContinuationMaxBytes = 32,
    TitleReport = 33,
    ModeDefault = 34,
    Mode = 35,
    UnknownSequence = 36,
    UnknownMaxBytes = 37,
    TerminfoName = 38,
    ClipboardRead = 39,
    ClipboardWriteMaxBytes = 40,
    ResizePullScrollback = 41,
    RenderHold = 42,
    SemanticPrompt = 43,
    Reset = 44,
    XtChecksumReport = 45,
    XtChecksumExtension = 46,
    ProgramStatus = 47,
    ResizeWindow = 48,
}

/// Terminal data kinds (`GhosttyTerminalData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyTerminalData {
    Invalid = 0,
    Cols = 1,
    Rows = 2,
    CursorX = 3,
    CursorY = 4,
    CursorPendingWrap = 5,
    ActiveScreen = 6,
    CursorVisible = 7,
    KittyKeyboardFlags = 8,
    Scrollbar = 9,
    CursorSgrStyle = 10,
    MouseTracking = 11,
    Title = 12,
    Pwd = 13,
    TotalRows = 14,
    ScrollbackRows = 15,
    WidthPx = 16,
    HeightPx = 17,
    ColorForeground = 18,
    ColorBackground = 19,
    ColorCursor = 20,
    ColorPalette = 21,
    MouseShape = 22,
    ColorForegroundDefault = 23,
    ColorBackgroundDefault = 24,
    ColorPaletteDefault = 25,
    KittyImageStorageLimit = 26,
    KittyImageMediumFile = 27,
    KittyImageMediumTempFile = 28,
    KittyImageMediumSharedMem = 29,
    KittyGraphics = 30,
    Selection = 31,
    ViewportActive = 32,
    VtProcessingError = 33,
    ScrollbackMaxBytes = 34,
    ScrollbackMaxLines = 35,
    ContinuationMaxBytes = 36,
    Mode = 37,
    VtGround = 38,
    CursorAtPrompt = 39,
    ClipboardWriteMaxBytes = 40,
    MouseShapeData = 41,
    MemoryUsage = 42,
    MouseShiftCapture = 43,
}

/// Render state data kinds (`GhosttyRenderStateData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyRenderStateData {
    Invalid = 0,
    Cols = 1,
    Rows = 2,
    Dirty = 3,
    RowIterator = 4,
    ColorBackground = 5,
    ColorForeground = 6,
    ColorCursor = 7,
    ColorCursorHasValue = 8,
    ColorPalette = 9,
    CursorVisualStyle = 10,
    CursorVisible = 11,
    CursorBlinking = 12,
    CursorPasswordInput = 13,
    CursorViewportHasValue = 14,
    CursorViewportX = 15,
    CursorViewportY = 16,
    CursorViewportWideTail = 17,
    Cursor = 18,
    Colors = 19,
    Overscan = 20,
    OverscanRequest = 21,
    ImageIterator = 22,
    ImagePlacementsGeneration = 23,
}

/// Where an image draws relative to the text (`GhosttyImageLayer`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyImageLayer {
    BelowBackground = 0,
    BelowText = 1,
    AboveText = 2,
}

/// Data kinds for one image placement (`GhosttyRenderStateImageData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyRenderStateImageData {
    Invalid = 0,
    Protocol = 1,
    ImageId = 2,
    ImageGeneration = 3,
    Layer = 4,
    Z = 5,
    ViewportCol = 6,
    ViewportRow = 7,
    GridCols = 8,
    GridRows = 9,
    CellOffsetX = 10,
    CellOffsetY = 11,
    PixelWidth = 12,
    PixelHeight = 13,
    SourceX = 14,
    SourceY = 15,
    SourceWidth = 16,
    SourceHeight = 17,
    KittyPlacementId = 18,
    KittyKind = 19,
}

/// Pixel formats a stored Kitty image can report
/// (`GhosttyKittyImageFormat`); PNG is decoded before storage.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyKittyImageFormat {
    Rgb = 0,
    Rgba = 1,
    Png = 2,
    GrayAlpha = 3,
    Gray = 4,
}

/// Data kinds for a stored Kitty image
/// (`GhosttyKittyGraphicsImageData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyKittyGraphicsImageData {
    Invalid = 0,
    Id = 1,
    Number = 2,
    Width = 3,
    Height = 4,
    Format = 5,
    Compression = 6,
    Pixels = 7,
    ExpectedLen = 8,
    Generation = 9,
}

/// Render state row data kinds (`GhosttyRenderStateRowData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyRenderStateRowData {
    Invalid = 0,
    Dirty = 1,
    Raw = 2,
    Cells = 3,
    Selection = 4,
    CellsRaw = 5,
    ViewportY = 6,
    Id = 7,
}

/// Render state row cell data kinds (`GhosttyRenderStateRowCellsData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyRenderStateRowCellsData {
    Invalid = 0,
    Raw = 1,
    Style = 2,
    GraphemesLen = 3,
    GraphemesBuf = 4,
    BgColor = 5,
    FgColor = 6,
    Selected = 7,
    HasStyling = 8,
}

/// Cell data kinds (`GhosttyCellData`), read with `ghostty_cell_get`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyCellData {
    Invalid = 0,
    Codepoint = 1,
    ContentTag = 2,
    Wide = 3,
    HasText = 4,
    HasStyling = 5,
    StyleId = 6,
    HasHyperlink = 7,
    Protected = 8,
    SemanticContent = 9,
    ColorPalette = 10,
    ColorRgb = 11,
}

/// Cell content tag (`GhosttyCellContentTag`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyCellContentTag {
    Codepoint = 0,
    CodepointGrapheme = 1,
    BgColorPalette = 2,
    BgColorRgb = 3,
}

/// Build info keys (`GhosttyBuildInfo`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyBuildInfo {
    Invalid = 0,
    Simd = 1,
    KittyGraphics = 2,
    TmuxControlMode = 3,
    Optimize = 4,
    VersionString = 5,
    VersionMajor = 6,
    VersionMinor = 7,
    VersionPatch = 8,
    VersionPre = 9,
    VersionBuild = 10,
    FeatureSnapshot = 11,
    FeatureFormatter = 12,
    FeatureSelection = 13,
    FeatureSearch = 14,
    FeatureRenderState = 15,
    FeatureInputEncode = 16,
    FeatureColor = 17,
    FeatureGridIntrospection = 18,
    FeatureGlyphProtocol = 19,
}

/// RGB color.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GhosttyColorRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Palette index (`GhosttyColorPaletteIndex`).
pub type GhosttyColorPaletteIndex = u8;

/// The active palette size (`GhosttyColorRgb[256]`).
pub const GHOSTTY_PALETTE_LEN: usize = 256;

/// Cursor visual style (`GhosttyCursorStyle`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyCursorStyle {
    Bar = 0,
    Block = 1,
    Underline = 2,
    BlockHollow = 3,
}

/// Style color tags (`GhosttyStyleColorTag`), stored in `GhosttyStyleColor::tag`.
pub const GHOSTTY_STYLE_COLOR_NONE: u8 = 0;
pub const GHOSTTY_STYLE_COLOR_PALETTE: u8 = 1;
pub const GHOSTTY_STYLE_COLOR_RGB: u8 = 2;

/// Style color data union (`GhosttyStyleColorValue`).
#[repr(C)]
#[derive(Copy, Clone)]
pub union GhosttyStyleColorValue {
    pub palette: GhosttyColorPaletteIndex,
    pub rgb: GhosttyColorRgb,
}

/// Style color (`GhosttyStyleColor`).
#[repr(C)]
#[derive(Copy, Clone)]
pub struct GhosttyStyleColor {
    pub tag: u8,
    pub value: GhosttyStyleColorValue,
}

/// Style flags (`GhosttyStyleFlags`).
pub type GhosttyStyleFlags = u16;

pub const GHOSTTY_STYLE_FLAG_BOLD: GhosttyStyleFlags = 1 << 0;
pub const GHOSTTY_STYLE_FLAG_ITALIC: GhosttyStyleFlags = 1 << 1;
pub const GHOSTTY_STYLE_FLAG_FAINT: GhosttyStyleFlags = 1 << 2;
pub const GHOSTTY_STYLE_FLAG_BLINK: GhosttyStyleFlags = 1 << 3;
pub const GHOSTTY_STYLE_FLAG_INVERSE: GhosttyStyleFlags = 1 << 4;
pub const GHOSTTY_STYLE_FLAG_INVISIBLE: GhosttyStyleFlags = 1 << 5;
pub const GHOSTTY_STYLE_FLAG_STRIKETHROUGH: GhosttyStyleFlags = 1 << 6;
pub const GHOSTTY_STYLE_FLAG_OVERLINE: GhosttyStyleFlags = 1 << 7;

/// Shift of the underline style inside `GhosttyStyleFlags`.
pub const GHOSTTY_STYLE_UNDERLINE_SHIFT: u32 = 8;
/// Mask of the underline style inside `GhosttyStyleFlags`.
pub const GHOSTTY_STYLE_UNDERLINE_MASK: GhosttyStyleFlags = 0x7 << GHOSTTY_STYLE_UNDERLINE_SHIFT;

/// Underline style (`GhosttySgrUnderline`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySgrUnderline {
    None = 0,
    Single = 1,
    Double = 2,
    Curly = 3,
    Dotted = 4,
    Dashed = 5,
}

/// Terminal cell style (`GhosttyStyle`, 16 bytes).
#[repr(C)]
#[derive(Copy, Clone)]
pub struct GhosttyStyle {
    pub fg_color: GhosttyStyleColor,
    pub bg_color: GhosttyStyleColor,
    pub underline_color: GhosttyStyleColor,
    pub flags: GhosttyStyleFlags,
    pub reserved: u16,
}

/// Keyboard modifiers (`GhosttyMods`).
pub type GhosttyMods = u16;

pub const GHOSTTY_MODS_SHIFT: GhosttyMods = 1 << 0;
pub const GHOSTTY_MODS_CTRL: GhosttyMods = 1 << 1;
pub const GHOSTTY_MODS_ALT: GhosttyMods = 1 << 2;
pub const GHOSTTY_MODS_SUPER: GhosttyMods = 1 << 3;
pub const GHOSTTY_MODS_CAPS_LOCK: GhosttyMods = 1 << 4;
pub const GHOSTTY_MODS_NUM_LOCK: GhosttyMods = 1 << 5;
pub const GHOSTTY_MODS_SHIFT_SIDE: GhosttyMods = 1 << 6;
pub const GHOSTTY_MODS_CTRL_SIDE: GhosttyMods = 1 << 7;
pub const GHOSTTY_MODS_ALT_SIDE: GhosttyMods = 1 << 8;
pub const GHOSTTY_MODS_SUPER_SIDE: GhosttyMods = 1 << 9;

/// Opaque key event handle (`struct GhosttyKeyEventImpl*`).
pub type GhosttyKeyEvent = *mut c_void;
/// Opaque key encoder handle.
pub type GhosttyKeyEncoder = *mut c_void;
/// Opaque mouse event handle.
pub type GhosttyMouseEvent = *mut c_void;
/// Opaque mouse encoder handle.
pub type GhosttyMouseEncoder = *mut c_void;

/// Key action (`GhosttyKeyAction`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyKeyAction {
    Release = 0,
    Press = 1,
    Repeat = 2,
}

/// Physical keys (`GhosttyKey`). Values follow the W3C `KeyboardEvent.code`
/// standard; only the keys `tking` maps today are listed.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyKey {
    Unidentified = 0,
    Backquote = 1,
    Backslash = 2,
    BracketLeft = 3,
    BracketRight = 4,
    Comma = 5,
    Digit0 = 6,
    Digit1 = 7,
    Digit2 = 8,
    Digit3 = 9,
    Digit4 = 10,
    Digit5 = 11,
    Digit6 = 12,
    Digit7 = 13,
    Digit8 = 14,
    Digit9 = 15,
    Equal = 16,
    IntlBackslash = 17,
    IntlRo = 18,
    IntlYen = 19,
    A = 20,
    B = 21,
    C = 22,
    D = 23,
    E = 24,
    F = 25,
    G = 26,
    H = 27,
    I = 28,
    J = 29,
    K = 30,
    L = 31,
    M = 32,
    N = 33,
    O = 34,
    P = 35,
    Q = 36,
    R = 37,
    S = 38,
    T = 39,
    U = 40,
    V = 41,
    W = 42,
    X = 43,
    Y = 44,
    Z = 45,
    Minus = 46,
    Period = 47,
    Quote = 48,
    Semicolon = 49,
    Slash = 50,
    AltLeft = 51,
    AltRight = 52,
    Backspace = 53,
    CapsLock = 54,
    ContextMenu = 55,
    ControlLeft = 56,
    ControlRight = 57,
    Enter = 58,
    MetaLeft = 59,
    MetaRight = 60,
    ShiftLeft = 61,
    ShiftRight = 62,
    Space = 63,
    Tab = 64,
    Convert = 65,
    KanaMode = 66,
    NonConvert = 67,
    Delete = 68,
    End = 69,
    Help = 70,
    Home = 71,
    Insert = 72,
    PageDown = 73,
    PageUp = 74,
    ArrowDown = 75,
    ArrowLeft = 76,
    ArrowRight = 77,
    ArrowUp = 78,
    NumLock = 79,
    Numpad0 = 80,
    Numpad1 = 81,
    Numpad2 = 82,
    Numpad3 = 83,
    Numpad4 = 84,
    Numpad5 = 85,
    Numpad6 = 86,
    Numpad7 = 87,
    Numpad8 = 88,
    Numpad9 = 89,
    NumpadAdd = 90,
    NumpadBackspace = 91,
    NumpadClear = 92,
    NumpadClearEntry = 93,
    NumpadComma = 94,
    NumpadDecimal = 95,
    NumpadDivide = 96,
    NumpadEnter = 97,
    NumpadEqual = 98,
    NumpadMemoryAdd = 99,
    NumpadMemoryClear = 100,
    NumpadMemoryRecall = 101,
    NumpadMemoryStore = 102,
    NumpadMemorySubtract = 103,
    NumpadMultiply = 104,
    NumpadParenLeft = 105,
    NumpadParenRight = 106,
    NumpadSubtract = 107,
    NumpadSeparator = 108,
    NumpadUp = 109,
    NumpadDown = 110,
    NumpadRight = 111,
    NumpadLeft = 112,
    NumpadBegin = 113,
    NumpadHome = 114,
    NumpadEnd = 115,
    NumpadInsert = 116,
    NumpadDelete = 117,
    NumpadPageUp = 118,
    NumpadPageDown = 119,
    Escape = 120,
    F1 = 121,
    F2 = 122,
    F3 = 123,
    F4 = 124,
    F5 = 125,
    F6 = 126,
    F7 = 127,
    F8 = 128,
    F9 = 129,
    F10 = 130,
    F11 = 131,
    F12 = 132,
    F13 = 133,
    F14 = 134,
    F15 = 135,
    F16 = 136,
    F17 = 137,
    F18 = 138,
    F19 = 139,
    F20 = 140,
    F21 = 141,
    F22 = 142,
    F23 = 143,
    F24 = 144,
    F25 = 145,
    Fn = 146,
    FnLock = 147,
    PrintScreen = 148,
    ScrollLock = 149,
    Pause = 150,
    BrowserBack = 151,
    BrowserFavorites = 152,
    BrowserForward = 153,
    BrowserHome = 154,
    BrowserRefresh = 155,
    BrowserSearch = 156,
    BrowserStop = 157,
    Eject = 158,
    LaunchApp1 = 159,
    LaunchApp2 = 160,
    LaunchMail = 161,
    MediaPlayPause = 162,
    MediaSelect = 163,
    MediaStop = 164,
    MediaTrackNext = 165,
    MediaTrackPrevious = 166,
    Power = 167,
    Sleep = 168,
    AudioVolumeDown = 169,
    AudioVolumeMute = 170,
    AudioVolumeUp = 171,
    WakeUp = 172,
    Copy = 173,
    Cut = 174,
    Paste = 175,
}

/// Key encoder options (`GhosttyKeyEncoderOption`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyKeyEncoderOption {
    Invalid = 0,
    CursorKeyApplication = 1,
    KeypadKeyApplication = 2,
    IgnoreKeypadWithNumlock = 3,
    AltEscPrefix = 4,
    ModifyOtherKeysState2 = 5,
    KittyFlags = 6,
    MacosOptionAsAlt = 7,
    BackarrowKeyMode = 8,
    Win32Input = 9,
}

/// Kitty keyboard protocol flags (`GhosttyKittyKeyFlags`).
pub type GhosttyKittyKeyFlags = u8;

pub const GHOSTTY_KITTY_KEY_DISABLED: GhosttyKittyKeyFlags = 0;
pub const GHOSTTY_KITTY_KEY_DISAMBIGUATE: GhosttyKittyKeyFlags = 1 << 0;
pub const GHOSTTY_KITTY_KEY_REPORT_EVENTS: GhosttyKittyKeyFlags = 1 << 1;
pub const GHOSTTY_KITTY_KEY_REPORT_ALTERNATES: GhosttyKittyKeyFlags = 1 << 2;
pub const GHOSTTY_KITTY_KEY_REPORT_ALL: GhosttyKittyKeyFlags = 1 << 3;
pub const GHOSTTY_KITTY_KEY_REPORT_ASSOCIATED: GhosttyKittyKeyFlags = 1 << 4;

/// Mouse action (`GhosttyMouseAction`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyMouseAction {
    Press = 0,
    Release = 1,
    Motion = 2,
}

/// Mouse button (`GhosttyMouseButton`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyMouseButton {
    Unknown = 0,
    Left = 1,
    Right = 2,
    Middle = 3,
    Four = 4,
    Five = 5,
    Six = 6,
    Seven = 7,
    Eight = 8,
    Nine = 9,
    Ten = 10,
    Eleven = 11,
}

/// Mouse position in surface-space pixels (`GhosttyMousePosition`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GhosttyMousePosition {
    pub x: f32,
    pub y: f32,
}

/// Mouse tracking mode (`GhosttyMouseTrackingMode`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyMouseTrackingMode {
    None = 0,
    X10 = 1,
    Normal = 2,
    Button = 3,
    Any = 4,
}

/// Mouse output format (`GhosttyMouseFormat`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyMouseFormat {
    X10 = 0,
    Utf8 = 1,
    Sgr = 2,
    Urxvt = 3,
    SgrPixels = 4,
}

/// Mouse encoder geometry (`GhosttyMouseEncoderSize`, a sized struct).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GhosttyMouseEncoderSize {
    pub size: usize,
    pub screen_width: u32,
    pub screen_height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub padding_top: u32,
    pub padding_bottom: u32,
    pub padding_right: u32,
    pub padding_left: u32,
}

impl GhosttyMouseEncoderSize {
    /// A `GhosttyMouseEncoderSize` with `size` set to `sizeof` (`GHOSTTY_INIT_SIZED`).
    pub fn new() -> GhosttyMouseEncoderSize {
        GhosttyMouseEncoderSize {
            size: core::mem::size_of::<GhosttyMouseEncoderSize>(),
            ..Default::default()
        }
    }
}

/// Mouse encoder options (`GhosttyMouseEncoderOption`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyMouseEncoderOption {
    Invalid = 0,
    Event = 1,
    Format = 2,
    Size = 3,
    AnyButtonPressed = 4,
    TrackLastCell = 5,
}

/// Why a paste happened (`GhosttyPasteSource`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyPasteSource {
    Clipboard = 0,
    Text = 1,
}

/// Clipboard location (`GhosttyClipboardLocation`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyClipboardLocation {
    Standard = 0,
    Selection = 1,
    Primary = 2,
}

/// One MIME representation in a clipboard request
/// (`GhosttyClipboardContent`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyClipboardContent {
    pub mime: GhosttyString,
    pub data: GhosttyString,
}

/// Clipboard write outcome (`GhosttyClipboardWriteResult`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyClipboardWriteResult {
    Success = 0,
    Denied = 1,
    Unsupported = 2,
    Busy = 3,
    InvalidData = 4,
    IoError = 5,
}

/// The reply to a clipboard write request (`GhosttyClipboardWriteReply`, a
/// sized struct).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyClipboardWriteReply {
    pub size: usize,
    pub result: GhosttyClipboardWriteResult,
    pub remember: bool,
}

impl GhosttyClipboardWriteReply {
    /// A zeroed reply with `size` set (`GHOSTTY_INIT_SIZED`).
    pub fn new(result: GhosttyClipboardWriteResult) -> GhosttyClipboardWriteReply {
        GhosttyClipboardWriteReply {
            size: core::mem::size_of::<GhosttyClipboardWriteReply>(),
            result,
            remember: false,
        }
    }
}

/// A synchronous clipboard write request (`GhosttyClipboardWrite`).
pub type GhosttyClipboardWrite = GhosttyClipboardWriteImpl;

/// Reply function borrowed from a write request.
pub type GhosttyClipboardWriteReplyFn = Option<
    unsafe extern "C" fn(
        write: *const GhosttyClipboardWriteImpl,
        reply: *const GhosttyClipboardWriteReply,
    ),
>;

/// Layout of `GhosttyClipboardWrite`; 64 bytes on 64-bit targets.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyClipboardWriteImpl {
    pub location: GhosttyClipboardLocation,
    pub contents: *const GhosttyClipboardContent,
    pub contents_len: usize,
    pub name: GhosttyString,
    pub granted: bool,
    pub can_remember: bool,
    pub ctx: *const c_void,
    pub reply: GhosttyClipboardWriteReplyFn,
}

/// Clipboard read outcome (`GhosttyClipboardReadResult`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyClipboardReadResult {
    Success = 0,
    Denied = 1,
    Unsupported = 2,
    Busy = 3,
    IoError = 4,
}

/// The reply to a clipboard read request (`GhosttyClipboardReadReply`, a
/// sized struct).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyClipboardReadReply {
    pub size: usize,
    pub result: GhosttyClipboardReadResult,
    pub contents: *const GhosttyClipboardContent,
    pub contents_len: usize,
    pub available: *const GhosttyString,
    pub available_len: usize,
    pub remember: bool,
}

impl GhosttyClipboardReadReply {
    /// A zeroed reply with `size` set (`GHOSTTY_INIT_SIZED`).
    pub fn new(result: GhosttyClipboardReadResult) -> GhosttyClipboardReadReply {
        GhosttyClipboardReadReply {
            size: core::mem::size_of::<GhosttyClipboardReadReply>(),
            result,
            contents: std::ptr::null(),
            contents_len: 0,
            available: std::ptr::null(),
            available_len: 0,
            remember: false,
        }
    }
}

/// A synchronous clipboard read request (`GhosttyClipboardRead`).
pub type GhosttyClipboardRead = GhosttyClipboardReadImpl;

/// Reply function borrowed from a read request.
pub type GhosttyClipboardReadReplyFn = Option<
    unsafe extern "C" fn(
        read: *const GhosttyClipboardReadImpl,
        reply: *const GhosttyClipboardReadReply,
    ),
>;

/// Layout of `GhosttyClipboardRead`; 72 bytes on 64-bit targets.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyClipboardReadImpl {
    pub location: GhosttyClipboardLocation,
    pub mimes: *const GhosttyString,
    pub mimes_len: usize,
    pub list: bool,
    pub name: GhosttyString,
    pub granted: bool,
    pub can_remember: bool,
    pub ctx: *const c_void,
    pub reply: GhosttyClipboardReadReplyFn,
}

/// Callback type for `GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE`.
pub type GhosttyTerminalClipboardWriteFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        write: *const GhosttyClipboardWriteImpl,
    ),
>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_CLIPBOARD_READ`.
pub type GhosttyTerminalClipboardReadFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        read: *const GhosttyClipboardReadImpl,
    ),
>;

/// Write callback (`GhosttyWriterFn`).
pub type GhosttyWriterFn =
    Option<unsafe extern "C" fn(userdata: *mut c_void, data: *const u8, len: usize) -> bool>;

/// A byte destination (`GhosttyWriter`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyWriter {
    pub write: GhosttyWriterFn,
    pub userdata: *mut c_void,
}

/// MIME reader callback (`GhosttyMimeReaderFn`).
pub type GhosttyMimeReaderFn = Option<
    unsafe extern "C" fn(userdata: *mut c_void, mime: GhosttyString, writer: GhosttyWriter) -> bool,
>;

/// A MIME-typed content source (`GhosttyMimeReader`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyMimeReader {
    pub read: GhosttyMimeReaderFn,
    pub userdata: *mut c_void,
}

/// A paste request (`GhosttyPaste`, a sized struct).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyPaste {
    pub size: usize,
    pub location: GhosttyClipboardLocation,
    pub source: GhosttyPasteSource,
    pub mimes: *const GhosttyString,
    pub mimes_len: usize,
    pub reader: GhosttyMimeReader,
    pub allow_unsafe: bool,
}

impl GhosttyPaste {
    /// A zeroed paste request with `size` set (`GHOSTTY_INIT_SIZED`).
    #[allow(clippy::new_without_default)]
    pub fn new() -> GhosttyPaste {
        GhosttyPaste {
            size: core::mem::size_of::<GhosttyPaste>(),
            location: GhosttyClipboardLocation::Standard,
            source: GhosttyPasteSource::Clipboard,
            mimes: std::ptr::null(),
            mimes_len: 0,
            reader: GhosttyMimeReader {
                read: None,
                userdata: std::ptr::null_mut(),
            },
            allow_unsafe: false,
        }
    }
}

/// Borrowed string (`ptr` may be null when `len` is 0).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyString {
    pub ptr: *const u8,
    pub len: usize,
}

/// Semantic prompt event kind (`GhosttySemanticPromptKind`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySemanticPromptKind {
    Invalid = 0,
    PromptStart = 1,
    InputStart = 2,
    OutputStart = 3,
    CommandEnd = 4,
}

/// Which prompt a `PromptStart` event starts
/// (`GhosttySemanticPromptPromptKind`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySemanticPromptPromptKind {
    Primary = 0,
    Right = 1,
    Continuation = 2,
    Secondary = 3,
}

/// A step of a command reported by the shell (`GhosttyTerminalSemanticPrompt`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyTerminalSemanticPrompt {
    pub kind: GhosttySemanticPromptKind,
    pub prompt_kind: GhosttySemanticPromptPromptKind,
    pub has_exit_code: bool,
    pub exit_code: i32,
    pub command: GhosttyString,
    pub error: GhosttyString,
}

/// A desktop notification request (`GhosttyTerminalDesktopNotification`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyTerminalDesktopNotification {
    pub title: GhosttyString,
    pub body: GhosttyString,
}

/// State of a terminal progress report (`GhosttyTerminalProgressState`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyTerminalProgressState {
    Remove = 0,
    Set = 1,
    Error = 2,
    Indeterminate = 3,
    Pause = 4,
}

/// A progress report emitted by the running program
/// (`GhosttyTerminalProgressReport`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyTerminalProgressReport {
    pub state: GhosttyTerminalProgressState,
    /// 0 through 100, or -1 when the program omitted it.
    pub progress: i8,
}

/// Caller-provided codepoint buffer (`GhosttyCodepointBuffer`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyCodepointBuffer {
    pub ptr: *mut u32,
    pub cap: usize,
    pub len: usize,
}

/// Point coordinate (`GhosttyPointCoordinate`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GhosttyPointCoordinate {
    pub x: u16,
    pub y: u32,
}

/// Point value union; only `coordinate` is used.
#[repr(C)]
#[derive(Copy, Clone)]
pub union GhosttyPointValue {
    pub coordinate: GhosttyPointCoordinate,
    pub _padding: [u64; 2],
}

/// Point reference (`GhosttyPoint`).
#[repr(C)]
#[derive(Copy, Clone)]
pub struct GhosttyPoint {
    pub tag: i32,
    pub value: GhosttyPointValue,
}

/// `GHOSTTY_POINT_TAG_VIEWPORT`.
pub const GHOSTTY_POINT_TAG_VIEWPORT: i32 = 1;

impl GhosttyPoint {
    pub fn viewport(x: u16, y: u32) -> GhosttyPoint {
        GhosttyPoint {
            tag: GHOSTTY_POINT_TAG_VIEWPORT,
            value: GhosttyPointValue {
                coordinate: GhosttyPointCoordinate { x, y },
            },
        }
    }
}

/// Borrowed grid reference (`GhosttyGridRef`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyGridRef {
    pub node: *mut c_void,
    pub x: u16,
    pub y: u16,
}

/// A range of terminal content (`GhosttySelection`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttySelection {
    pub start: GhosttyGridRef,
    pub end: GhosttyGridRef,
    pub rectangle: bool,
}

/// Options for `ghostty_terminal_select_word`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyTerminalSelectWordOptions {
    pub size: usize,
    pub reference: GhosttyGridRef,
    pub boundary_codepoints: *const u32,
    pub boundary_codepoints_len: usize,
}

/// Options for `ghostty_terminal_select_line`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyTerminalSelectLineOptions {
    pub size: usize,
    pub reference: GhosttyGridRef,
    pub whitespace: *const u32,
    pub whitespace_len: usize,
    pub semantic_prompt_boundary: bool,
}

/// A tracked grid reference handle (`GhosttyTrackedGridRef`).
pub type GhosttyTrackedGridRef = *mut c_void;

/// A formatter handle (`GhosttyFormatter`).
pub type GhosttyFormatter = *mut c_void;

/// Formatter options (`GhosttyFormatterOption`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyFormatterOption {
    Invalid = 0,
    Emit = 1,
    Unwrap = 2,
    Trim = 3,
    Selection = 4,
    Extras = 5,
}

/// Formatter output format (`GhosttyFormatterFormat`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyFormatterFormat {
    Plain = 0,
    Vt = 1,
    Html = 2,
}

/// Scrollbar state for the terminal viewport (`GhosttyTerminalScrollbar`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GhosttyTerminalScrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

/// Scroll viewport behavior tag (`GhosttyTerminalScrollViewportTag`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyTerminalScrollViewportTag {
    Top = 0,
    Bottom = 1,
    Delta = 2,
    Row = 3,
    DeltaPrompt = 4,
}

/// Scroll viewport value union (`GhosttyTerminalScrollViewportValue`).
#[repr(C)]
#[derive(Clone, Copy)]
pub union GhosttyTerminalScrollViewportValue {
    pub delta: isize,
    pub row: usize,
    pub delta_prompt: isize,
    pub _padding: [u64; 2],
}

/// Tagged union for scroll viewport behavior
/// (`GhosttyTerminalScrollViewport`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GhosttyTerminalScrollViewport {
    pub tag: GhosttyTerminalScrollViewportTag,
    pub value: GhosttyTerminalScrollViewportValue,
}

impl GhosttyTerminalScrollViewport {
    pub fn delta(delta: isize) -> GhosttyTerminalScrollViewport {
        GhosttyTerminalScrollViewport {
            tag: GhosttyTerminalScrollViewportTag::Delta,
            value: GhosttyTerminalScrollViewportValue { delta },
        }
    }

    pub fn bottom() -> GhosttyTerminalScrollViewport {
        GhosttyTerminalScrollViewport {
            tag: GhosttyTerminalScrollViewportTag::Bottom,
            value: GhosttyTerminalScrollViewportValue { delta: 0 },
        }
    }

    pub fn row(row: usize) -> GhosttyTerminalScrollViewport {
        GhosttyTerminalScrollViewport {
            tag: GhosttyTerminalScrollViewportTag::Row,
            value: GhosttyTerminalScrollViewportValue { row },
        }
    }

    pub fn delta_prompt(delta: isize) -> GhosttyTerminalScrollViewport {
        GhosttyTerminalScrollViewport {
            tag: GhosttyTerminalScrollViewportTag::DeltaPrompt,
            value: GhosttyTerminalScrollViewportValue {
                delta_prompt: delta,
            },
        }
    }
}

/// Callback type for `GHOSTTY_TERMINAL_OPT_WRITE_PTY`.
pub type GhosttyTerminalWritePtyFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        data: *const u8,
        len: usize,
    ),
>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_BELL`.
pub type GhosttyTerminalBellFn =
    Option<unsafe extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void)>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_TITLE_CHANGED`.
pub type GhosttyTerminalTitleChangedFn =
    Option<unsafe extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void)>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_PWD_CHANGED`.
pub type GhosttyTerminalPwdChangedFn =
    Option<unsafe extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void)>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_SEMANTIC_PROMPT`.
pub type GhosttyTerminalSemanticPromptFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        event: *const GhosttyTerminalSemanticPrompt,
    ),
>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_DESKTOP_NOTIFICATION`.
pub type GhosttyTerminalDesktopNotificationFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        notification: *const GhosttyTerminalDesktopNotification,
    ),
>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_PROGRESS_REPORT`.
pub type GhosttyTerminalProgressReportFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        report: *const GhosttyTerminalProgressReport,
    ),
>;

/// Callback type for `GHOSTTY_TERMINAL_OPT_RESET`.
pub type GhosttyTerminalResetFn =
    Option<unsafe extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void)>;

/// An opaque grid row (`GhosttyRow`, a `uint64_t`).
pub type GhosttyRow = u64;

/// Row data kinds (`GhosttyRowData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyRowData {
    Invalid = 0,
    Wrap = 1,
    WrapContinuation = 2,
    Grapheme = 3,
    Styled = 4,
    Hyperlink = 5,
    SemanticPrompt = 6,
    KittyVirtualPlaceholder = 7,
    Dirty = 8,
}

/// Semantic prompt state of a row (`GhosttyRowSemanticPrompt`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyRowSemanticPrompt {
    None = 0,
    Prompt = 1,
    PromptContinuation = 2,
}

/// Callback type for `GHOSTTY_TERMINAL_OPT_ENQUIRY`; the returned string must
/// stay valid until the callback returns.
pub type GhosttyTerminalEnquiryFn =
    Option<unsafe extern "C" fn(terminal: GhosttyTerminal, userdata: *mut c_void) -> GhosttyString>;

/// A search handle (`struct GhosttySearchImpl*`).
pub type GhosttySearch = *mut c_void;

/// Progress state of a search (`GhosttySearchStatus`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySearchStatus {
    /// `ghostty_search_tick` can make progress without terminal access.
    Running = 0,
    /// Blocked until `ghostty_search_feed`; also the state right after a
    /// needle is set.
    FeedRequired = 1,
    /// Caught up with the terminal as of the last feed.
    Complete = 2,
}

/// Scroll policy for `ghostty_search_select_next/prev` (`GhosttySearchScroll`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySearchScroll {
    IfNeeded = 0,
    None = 1,
}

/// Search data readable with `ghostty_search_get` (`GhosttySearchData`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySearchData {
    Invalid = 0,
    Status = 1,
    Needle = 2,
    TotalMatches = 3,
    SelectedIndex = 4,
    SelectedMatch = 5,
    Matches = 6,
    ViewportMatches = 7,
    SelectScroll = 8,
}

/// Search options writable with `ghostty_search_set` (`GhosttySearchOption`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySearchOption {
    Invalid = 0,
    Needle = 1,
    SelectScroll = 4,
}

/// A caller-provided buffer of selections (`GhosttySelectionBuffer`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttySelectionBuffer {
    pub ptr: *mut GhosttySelection,
    pub cap: usize,
    pub len: usize,
}

/// Point coordinate system (`GhosttyPointTag`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttyPointTag {
    Active = 0,
    Viewport = 1,
    Screen = 2,
    History = 3,
}

unsafe extern "C" {
    // build_info.h / version.h
    pub fn ghostty_version() -> *const c_char;
    pub fn ghostty_build_info(data: GhosttyBuildInfo, out: *mut c_void) -> GhosttyResult;

    // terminal.h
    pub fn ghostty_terminal_new(
        allocator: *const c_void,
        terminal: *mut GhosttyTerminal,
        cols: u16,
        rows: u16,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_free(terminal: GhosttyTerminal);
    pub fn ghostty_terminal_reset(terminal: GhosttyTerminal);
    pub fn ghostty_terminal_resize(
        terminal: GhosttyTerminal,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_set(
        terminal: GhosttyTerminal,
        option: GhosttyTerminalOption,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_vt_write(terminal: GhosttyTerminal, data: *const u8, len: usize);
    pub fn ghostty_terminal_get(
        terminal: GhosttyTerminal,
        data: GhosttyTerminalData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_scroll_viewport(
        terminal: GhosttyTerminal,
        behavior: GhosttyTerminalScrollViewport,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_grid_ref(
        terminal: GhosttyTerminal,
        point: GhosttyPoint,
        out_ref: *mut GhosttyGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_grid_ref_track(
        terminal: GhosttyTerminal,
        point: GhosttyPoint,
        out_ref: *mut GhosttyTrackedGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_tracked_grid_ref_free(reference: GhosttyTrackedGridRef);
    pub fn ghostty_tracked_grid_ref_snapshot(
        reference: GhosttyTrackedGridRef,
        out_ref: *mut GhosttyGridRef,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_word(
        terminal: GhosttyTerminal,
        options: *const GhosttyTerminalSelectWordOptions,
        out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_select_line(
        terminal: GhosttyTerminal,
        options: *const GhosttyTerminalSelectLineOptions,
        out_selection: *mut GhosttySelection,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_point_from_grid_ref(
        terminal: GhosttyTerminal,
        reference: *const GhosttyGridRef,
        tag: GhosttyPointTag,
        out: *mut GhosttyPointCoordinate,
    ) -> GhosttyResult;
    pub fn ghostty_terminal_selection_contains(
        terminal: GhosttyTerminal,
        selection: *const GhosttySelection,
        point: GhosttyPoint,
        out_contains: *mut bool,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_terminal_new(
        allocator: *const c_void,
        formatter: *mut GhosttyFormatter,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_set(
        formatter: GhosttyFormatter,
        option: GhosttyFormatterOption,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_format_buf(
        formatter: GhosttyFormatter,
        buf: *mut u8,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_formatter_free(formatter: GhosttyFormatter);

    // grid_ref.h
    pub fn ghostty_grid_ref_cell(
        reference: *const GhosttyGridRef,
        out_cell: *mut GhosttyCell,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_style(
        reference: *const GhosttyGridRef,
        out_style: *mut GhosttyStyle,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_hyperlink_uri(
        reference: *const GhosttyGridRef,
        buf: *mut u8,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;
    pub fn ghostty_grid_ref_row(
        reference: *const GhosttyGridRef,
        out_row: *mut GhosttyRow,
    ) -> GhosttyResult;

    // screen.h
    pub fn ghostty_row_get(
        row: GhosttyRow,
        data: GhosttyRowData,
        out: *mut c_void,
    ) -> GhosttyResult;

    // search.h
    pub fn ghostty_search_new(
        allocator: *const c_void,
        out_search: *mut GhosttySearch,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_search_free(search: GhosttySearch);
    pub fn ghostty_search_tick(
        search: GhosttySearch,
        out_status: *mut GhosttySearchStatus,
    ) -> GhosttyResult;
    pub fn ghostty_search_feed(search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_run(search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_select_next(search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_select_prev(search: GhosttySearch) -> GhosttyResult;
    pub fn ghostty_search_set(
        search: GhosttySearch,
        option: GhosttySearchOption,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_search_get(
        search: GhosttySearch,
        data: GhosttySearchData,
        value: *mut c_void,
    ) -> GhosttyResult;

    // screen.h
    pub fn ghostty_cell_get(
        cell: GhosttyCell,
        data: GhosttyCellData,
        out: *mut c_void,
    ) -> GhosttyResult;

    // key/event.h
    pub fn ghostty_key_event_new(
        allocator: *const c_void,
        event: *mut GhosttyKeyEvent,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_free(event: GhosttyKeyEvent);
    pub fn ghostty_key_event_set_action(
        event: GhosttyKeyEvent,
        action: GhosttyKeyAction,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_key(event: GhosttyKeyEvent, key: GhosttyKey) -> GhosttyResult;
    pub fn ghostty_key_event_set_mods(event: GhosttyKeyEvent, mods: GhosttyMods) -> GhosttyResult;
    pub fn ghostty_key_event_set_consumed_mods(
        event: GhosttyKeyEvent,
        mods: GhosttyMods,
    ) -> GhosttyResult;
    pub fn ghostty_key_event_set_utf8(event: GhosttyKeyEvent, utf8: GhosttyString)
    -> GhosttyResult;
    pub fn ghostty_key_event_set_unshifted_codepoint(
        event: GhosttyKeyEvent,
        codepoint: u32,
    ) -> GhosttyResult;

    // key/encoder.h
    pub fn ghostty_key_encoder_new(
        allocator: *const c_void,
        encoder: *mut GhosttyKeyEncoder,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_free(encoder: GhosttyKeyEncoder);
    pub fn ghostty_key_encoder_set(
        encoder: GhosttyKeyEncoder,
        option: GhosttyKeyEncoderOption,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_set_from_terminal(
        encoder: GhosttyKeyEncoder,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_key_encoder_encode(
        encoder: GhosttyKeyEncoder,
        event: GhosttyKeyEvent,
        buf: *mut u8,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;

    // mouse/event.h
    pub fn ghostty_mouse_event_new(
        allocator: *const c_void,
        event: *mut GhosttyMouseEvent,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_free(event: GhosttyMouseEvent);
    pub fn ghostty_mouse_event_set_action(
        event: GhosttyMouseEvent,
        action: GhosttyMouseAction,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_button(
        event: GhosttyMouseEvent,
        button: GhosttyMouseButton,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_clear_button(event: GhosttyMouseEvent) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_mods(
        event: GhosttyMouseEvent,
        mods: GhosttyMods,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_event_set_position(
        event: GhosttyMouseEvent,
        position: GhosttyMousePosition,
    ) -> GhosttyResult;

    // mouse/encoder.h
    pub fn ghostty_mouse_encoder_new(
        allocator: *const c_void,
        encoder: *mut GhosttyMouseEncoder,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_free(encoder: GhosttyMouseEncoder);
    pub fn ghostty_mouse_encoder_set(
        encoder: GhosttyMouseEncoder,
        option: GhosttyMouseEncoderOption,
        value: *const c_void,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_set_from_terminal(
        encoder: GhosttyMouseEncoder,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_mouse_encoder_encode(
        encoder: GhosttyMouseEncoder,
        event: GhosttyMouseEvent,
        buf: *mut u8,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;

    // paste.h
    pub fn ghostty_terminal_paste(
        terminal: GhosttyTerminal,
        paste: *const GhosttyPaste,
        out_pasted: *mut bool,
    ) -> GhosttyResult;
    pub fn ghostty_paste_encode(
        data: *mut c_char,
        data_len: usize,
        bracketed: bool,
        buf: *mut u8,
        buf_len: usize,
        out_written: *mut usize,
    ) -> GhosttyResult;

    // render.h
    pub fn ghostty_render_state_new(
        allocator: *const c_void,
        state: *mut GhosttyRenderState,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_free(state: GhosttyRenderState);
    pub fn ghostty_render_state_update(
        state: GhosttyRenderState,
        terminal: GhosttyTerminal,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_clean(state: GhosttyRenderState) -> GhosttyResult;
    pub fn ghostty_render_state_get(
        state: GhosttyRenderState,
        data: GhosttyRenderStateData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_iterator_new(
        allocator: *const c_void,
        out_iterator: *mut GhosttyRenderStateRowIterator,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_iterator_free(iterator: GhosttyRenderStateRowIterator);
    pub fn ghostty_render_state_image_iterator_new(
        allocator: *const c_void,
        out_iterator: *mut GhosttyRenderStateImageIterator,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_image_iterator_free(iterator: GhosttyRenderStateImageIterator);
    pub fn ghostty_render_state_image_iterator_next(
        iterator: GhosttyRenderStateImageIterator,
    ) -> bool;
    pub fn ghostty_render_state_image_get(
        iterator: GhosttyRenderStateImageIterator,
        data: GhosttyRenderStateImageData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_kitty_graphics_image(
        graphics: GhosttyKittyGraphics,
        image_id: u32,
    ) -> GhosttyKittyGraphicsImage;
    pub fn ghostty_kitty_graphics_image_get(
        image: GhosttyKittyGraphicsImage,
        data: GhosttyKittyGraphicsImageData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_iterator_next(iterator: GhosttyRenderStateRowIterator) -> bool;
    pub fn ghostty_render_state_row_get(
        iterator: GhosttyRenderStateRowIterator,
        data: GhosttyRenderStateRowData,
        out: *mut c_void,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_new(
        allocator: *const c_void,
        out_cells: *mut GhosttyRenderStateRowCells,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_free(cells: GhosttyRenderStateRowCells);
    pub fn ghostty_render_state_row_cells_select(
        cells: GhosttyRenderStateRowCells,
        x: u16,
    ) -> GhosttyResult;
    pub fn ghostty_render_state_row_cells_get(
        cells: GhosttyRenderStateRowCells,
        data: GhosttyRenderStateRowCellsData,
        out: *mut c_void,
    ) -> GhosttyResult;
}
