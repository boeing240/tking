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

/// Borrowed string (`ptr` may be null when `len` is 0).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GhosttyString {
    pub ptr: *const u8,
    pub len: usize,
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

/// Callback type for `GHOSTTY_TERMINAL_OPT_WRITE_PTY`.
pub type GhosttyTerminalWritePtyFn = Option<
    unsafe extern "C" fn(
        terminal: GhosttyTerminal,
        userdata: *mut c_void,
        data: *const u8,
        len: usize,
    ),
>;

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
    pub fn ghostty_terminal_grid_ref(
        terminal: GhosttyTerminal,
        point: GhosttyPoint,
        out_ref: *mut GhosttyGridRef,
    ) -> GhosttyResult;

    // grid_ref.h
    pub fn ghostty_grid_ref_cell(
        reference: *const GhosttyGridRef,
        out_cell: *mut GhosttyCell,
    ) -> GhosttyResult;

    // screen.h
    pub fn ghostty_cell_get(
        cell: GhosttyCell,
        data: GhosttyCellData,
        out: *mut c_void,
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
