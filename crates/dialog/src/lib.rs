//! Themed modal dialogs.
//!
//! A small frameless window painted in the terminal palette: a caption strip
//! with the title and a close mark, wrapped message text and a row of
//! buttons. It runs its own modal message loop, so a caller gets the chosen
//! button index back synchronously.

/// A color in the palette the dialog paints with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b }
    }

    pub const fn hex(hex: u32) -> Color {
        Color {
            r: (hex >> 16) as u8,
            g: (hex >> 8) as u8,
            b: hex as u8,
        }
    }

    /// Mix toward `to`; `amount` 0 keeps `self`, 1 returns `to`.
    pub fn blend(self, to: Color, amount: f32) -> Color {
        let amount = amount.clamp(0.0, 1.0);
        let mix = |from: u8, to: u8| -> u8 {
            (from as f32 + (to as f32 - from as f32) * amount)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Color {
            r: mix(self.r, to.r),
            g: mix(self.g, to.g),
            b: mix(self.b, to.b),
        }
    }

    /// Relative luminance in the WCAG sense.
    pub fn luminance(self) -> f32 {
        fn linear(channel: u8) -> f32 {
            let s = channel as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// Contrast ratio between two colors, 1.0 to 21.0.
    pub fn contrast(self, other: Color) -> f32 {
        let a = self.luminance();
        let b = other.luminance();
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

/// The colors a dialog paints with; the app passes its active theme and the
/// installer uses the default one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub foreground: Color,
    pub accent: Color,
    pub danger: Color,
}

impl Theme {
    /// The built-in Glass palette tking starts with.
    pub const fn glass() -> Theme {
        Theme {
            background: Color::hex(0x1b2038),
            foreground: Color::hex(0xf5f4ff),
            accent: Color::hex(0x98b3ff),
            danger: Color::hex(0xf58c9b),
        }
    }

    /// The older built-in Dracula palette.
    pub const fn dracula() -> Theme {
        Theme {
            background: Color::hex(0x282a36),
            foreground: Color::hex(0xf8f8f2),
            accent: Color::hex(0xbd93f9),
            danger: Color::hex(0xff5555),
        }
    }

    /// Whether the background is dark enough for a dark window frame.
    pub fn is_dark(&self) -> bool {
        self.background.luminance() < 0.5
    }
}

/// How a button stands out in the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Secondary,
    Primary,
    Danger,
}

/// One button of the row, left to right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub label: String,
    pub role: Role,
}

/// A modal dialog. Build it, add buttons, then call [`Dialog::show`].
pub struct Dialog<'a> {
    title: &'a str,
    message: &'a str,
    theme: &'a Theme,
    buttons: Vec<Button>,
    default: usize,
    cancel: Option<usize>,
    owner: Option<isize>,
}

impl<'a> Dialog<'a> {
    pub fn new(title: &'a str, message: &'a str, theme: &'a Theme) -> Dialog<'a> {
        Dialog {
            title,
            message,
            theme,
            buttons: Vec::new(),
            default: 0,
            cancel: None,
            owner: None,
        }
    }

    pub fn button(mut self, label: &str, role: Role) -> Dialog<'a> {
        self.buttons.push(Button {
            label: label.to_owned(),
            role,
        });
        self
    }

    /// The button Enter activates and the focus starts on.
    pub fn default_button(mut self, index: usize) -> Dialog<'a> {
        self.default = index;
        self
    }

    /// The button Escape and the close mark choose; defaults to the default
    /// button.
    pub fn cancel_button(mut self, index: usize) -> Dialog<'a> {
        self.cancel = Some(index);
        self
    }

    /// The window disabled while the dialog is open and centred under it.
    pub fn owner(mut self, hwnd: isize) -> Dialog<'a> {
        self.owner = Some(hwnd);
        self
    }

    /// Show the dialog and return the index of the button that was chosen.
    pub fn show(mut self) -> usize {
        if self.buttons.is_empty() {
            self.buttons.push(Button {
                label: "OK".to_owned(),
                role: Role::Primary,
            });
        }
        if self.default >= self.buttons.len() {
            self.default = 0;
        }
        let cancel = self
            .cancel
            .filter(|&index| index < self.buttons.len())
            .unwrap_or(self.default);
        #[cfg(windows)]
        {
            windows_impl::show(&self, cancel)
        }
        #[cfg(not(windows))]
        {
            let _ = cancel;
            eprintln!("tking: {}: {}", self.title, self.message);
            self.default
        }
    }
}

/// One row of a [`ListDialog`]: a title, a subtitle and a right-aligned status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub title: String,
    pub subtitle: String,
    pub status: String,
}

impl ListRow {
    pub fn new(
        title: impl Into<String>,
        subtitle: impl Into<String>,
        status: impl Into<String>,
    ) -> ListRow {
        ListRow {
            title: title.into(),
            subtitle: subtitle.into(),
            status: status.into(),
        }
    }
}

/// The chosen button and the selected row of a [`ListDialog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListResult {
    pub button: usize,
    pub row: Option<usize>,
}

/// Selection and scroll window shared by the list dialog's drawing and keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListView {
    len: usize,
    visible: usize,
    selected: Option<usize>,
    offset: usize,
}

impl ListView {
    pub fn new(len: usize, visible: usize) -> ListView {
        let visible = visible.max(1);
        ListView {
            len,
            visible,
            selected: (len > 0).then_some(0),
            offset: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn visible(&self) -> usize {
        self.visible
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn max_offset(&self) -> usize {
        self.len.saturating_sub(self.visible)
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        let end = (self.offset + self.visible).min(self.len);
        self.offset..end
    }

    pub fn row_at(&self, slot: usize) -> Option<usize> {
        if slot >= self.visible {
            return None;
        }
        let index = self.offset + slot;
        (index < self.len).then_some(index)
    }

    pub fn select(&mut self, index: usize) {
        if index < self.len {
            self.selected = Some(index);
            self.follow();
        }
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.len == 0 {
            return;
        }
        let current = self.selected.unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, self.len as isize - 1) as usize;
        self.selected = Some(next);
        self.follow();
    }

    pub fn page(&mut self, direction: isize) {
        self.move_by(direction * self.visible as isize);
    }

    pub fn home(&mut self) {
        if self.len > 0 {
            self.select(0);
        }
    }

    pub fn end(&mut self) {
        if self.len > 0 {
            self.select(self.len - 1);
        }
    }

    pub fn scroll_by(&mut self, delta: isize) {
        let max = self.max_offset() as isize;
        self.offset = (self.offset as isize + delta).clamp(0, max) as usize;
    }

    fn follow(&mut self) {
        let Some(selected) = self.selected else {
            return;
        };
        if selected < self.offset {
            self.offset = selected;
        } else if selected >= self.offset + self.visible {
            self.offset = selected + 1 - self.visible;
        }
        self.offset = self.offset.min(self.max_offset());
    }
}

/// A modal list dialog: message text, scrollable rows and a button row.
pub struct ListDialog<'a> {
    title: &'a str,
    message: &'a str,
    rows: Vec<ListRow>,
    theme: &'a Theme,
    buttons: Vec<Button>,
    default: usize,
    cancel: Option<usize>,
    owner: Option<isize>,
}

impl<'a> ListDialog<'a> {
    pub fn new(
        title: &'a str,
        message: &'a str,
        rows: Vec<ListRow>,
        theme: &'a Theme,
    ) -> ListDialog<'a> {
        ListDialog {
            title,
            message,
            rows,
            theme,
            buttons: Vec::new(),
            default: 0,
            cancel: None,
            owner: None,
        }
    }

    pub fn button(mut self, label: &str, role: Role) -> ListDialog<'a> {
        self.buttons.push(Button {
            label: label.to_owned(),
            role,
        });
        self
    }

    pub fn default_button(mut self, index: usize) -> ListDialog<'a> {
        self.default = index;
        self
    }

    pub fn cancel_button(mut self, index: usize) -> ListDialog<'a> {
        self.cancel = Some(index);
        self
    }

    pub fn owner(mut self, hwnd: isize) -> ListDialog<'a> {
        self.owner = Some(hwnd);
        self
    }

    /// Show the dialog and return the chosen button and selected row.
    pub fn show(mut self) -> ListResult {
        if self.buttons.is_empty() {
            self.buttons.push(Button {
                label: "Close".to_owned(),
                role: Role::Primary,
            });
        }
        if self.default >= self.buttons.len() {
            self.default = 0;
        }
        let cancel = self
            .cancel
            .filter(|&index| index < self.buttons.len())
            .unwrap_or(self.default);
        #[cfg(windows)]
        {
            windows_impl::show_list(&self, cancel)
        }
        #[cfg(not(windows))]
        {
            let _ = cancel;
            eprintln!("tking: {}: {}", self.title, self.message);
            for (index, row) in self.rows.iter().enumerate() {
                eprintln!(
                    "  {index}. {} — {} [{}]",
                    row.title, row.subtitle, row.status
                );
            }
            ListResult {
                button: self.default,
                row: (!self.rows.is_empty()).then_some(0),
            }
        }
    }
}

#[cfg(windows)]
mod windows_impl {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::rc::Rc;
    use std::sync::Once;

    use windows::Win32::Foundation::{
        BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
        DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CLEARTYPE_QUALITY,
        CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen,
        CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DeleteDC, DeleteObject,
        EndPaint, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, FillRect, GdiFlush, GetDC, GetMonitorInfoW,
        GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, HGDIOBJ, LineTo,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow, MoveToEx,
        OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, ReleaseDC, SRCCOPY, SelectObject, SetBkMode,
        SetTextColor, TEXTMETRICW, TRANSPARENT, TextOutW, UpdateWindow,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Controls::MARGINS;
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
        SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
        TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT,
        VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, GWLP_USERDATA, GetClientRect, GetCursorPos, GetMessageW,
        GetWindowLongPtrW, GetWindowRect, HMENU, HTCAPTION, IDC_ARROW, IsWindow, LoadCursorW, MSG,
        PostQuitMessage, RegisterClassExW, SW_SHOW, SendMessageW, SetForegroundWindow,
        SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE,
        WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSEXW,
        WS_EX_TOOLWINDOW, WS_POPUP, WS_SYSMENU,
    };
    use windows::core::{PCWSTR, w};

    use super::{Button, Color, Dialog, ListDialog, ListResult, ListRow, ListView, Role, Theme};

    const CLASS_NAME: PCWSTR = w!("TkingDialogWindow");
    const LIST_CLASS_NAME: PCWSTR = w!("TkingListDialogWindow");
    /// `WM_MOUSELEAVE`, missing from the crate's constant list.
    const WM_MOUSELEAVE: u32 = 0x02A3;
    /// The Windows close-button red, matching the app's header.
    const CLOSE_HOVER: Color = Color {
        r: 232,
        g: 17,
        b: 35,
    };
    const WIDTH: i32 = 440;
    const HEADER: i32 = 36;
    const SIDE: i32 = 20;
    const BODY_TOP: i32 = 18;
    const BODY_GAP: i32 = 16;
    const BOTTOM: i32 = 18;
    const BUTTON_HEIGHT: i32 = 30;
    const BUTTON_GAP: i32 = 8;
    const BUTTON_PAD: i32 = 14;
    const BUTTON_MIN: i32 = 78;
    const ITEM_RADIUS: i32 = 6;
    const CAPTION: i32 = 46;
    const TITLE_PX: f32 = 14.0;
    const BODY_PX: f32 = 14.0;
    const BUTTON_PX: f32 = 13.0;
    const LIST_WIDTH: i32 = 600;
    const LIST_MAX_ROWS: usize = 8;
    const ROW_HEIGHT: i32 = 46;
    const ROW_GAP: i32 = 4;
    const ROW_SIDE: i32 = 12;

    /// Glass surface blends over the theme background, shared with the app's
    /// overlays: surface, control, active and secondary label.
    const SURFACE_BLEND: f32 = 0.09;
    const CONTROL_BLEND: f32 = 0.13;
    const ACTIVE_BLEND: f32 = 0.21;
    const LABEL_BLEND: f32 = 0.75;
    const MUTED_BLEND: f32 = 0.62;
    const PRESSED_BLEND: f32 = 0.28;
    const MIN_CONTRAST: f32 = 4.5;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Hit {
        None,
        Close,
        Button(usize),
    }

    struct Fonts {
        title: HFONT,
        body: HFONT,
        button: HFONT,
        row: HFONT,
        small: HFONT,
    }

    impl Fonts {
        fn new(scale: f32) -> Fonts {
            let height = |logical: f32| -((logical * scale).round().max(1.0) as i32);
            let create = |logical: f32, weight: u32, face: PCWSTR| unsafe {
                CreateFontW(
                    height(logical),
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                    face,
                )
            };
            Fonts {
                title: create(TITLE_PX, FW_SEMIBOLD.0, w!("Segoe UI")),
                body: create(BODY_PX, FW_NORMAL.0, w!("Segoe UI")),
                button: create(BUTTON_PX, FW_SEMIBOLD.0, w!("Segoe UI")),
                row: create(13.5, FW_SEMIBOLD.0, w!("Segoe UI")),
                small: create(12.0, FW_NORMAL.0, w!("Segoe UI")),
            }
        }
    }

    impl Drop for Fonts {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(HGDIOBJ::from(self.title));
                let _ = DeleteObject(HGDIOBJ::from(self.body));
                let _ = DeleteObject(HGDIOBJ::from(self.button));
                let _ = DeleteObject(HGDIOBJ::from(self.row));
                let _ = DeleteObject(HGDIOBJ::from(self.small));
            }
        }
    }

    struct ButtonLayout {
        rect: RECT,
        label: Vec<u16>,
    }

    struct Layout {
        scale: f32,
        width: i32,
        height: i32,
        header: i32,
        side: i32,
        close: RECT,
        body_top: i32,
        line_height: i32,
        lines: Vec<Vec<u16>>,
        buttons: Vec<ButtonLayout>,
        radius: i32,
        focus_width: f32,
    }

    impl Layout {
        fn new(dialog: &Dialog<'_>, fonts: &Fonts, hdc: HDC, scale: f32) -> Layout {
            let px = |logical: f32| (logical * scale).round().max(0.0) as i32;
            let header = px(HEADER as f32);
            let side = px(SIDE as f32);
            let body_top_gap = px(BODY_TOP as f32);
            let body_gap = px(BODY_GAP as f32);
            let bottom = px(BOTTOM as f32);
            let button_height = px(BUTTON_HEIGHT as f32);
            let button_gap = px(BUTTON_GAP as f32);
            let button_pad = px(BUTTON_PAD as f32);
            let button_min = px(BUTTON_MIN as f32);

            let old = unsafe { SelectObject(hdc, fonts.button) };
            let mut labels = Vec::with_capacity(dialog.buttons.len());
            let mut widths = Vec::with_capacity(dialog.buttons.len());
            for button in &dialog.buttons {
                let label: Vec<u16> = button.label.encode_utf16().collect();
                let mut size = SIZE::default();
                if !label.is_empty() {
                    unsafe {
                        let _ = GetTextExtentPoint32W(hdc, &label, &mut size);
                    }
                }
                widths.push((size.cx + button_pad * 2).max(button_min));
                labels.push(label);
            }
            let gaps = button_gap * dialog.buttons.len().saturating_sub(1) as i32;
            let row_width: i32 = widths.iter().sum::<i32>() + gaps;
            let width = px(WIDTH as f32).max(row_width + side * 2);

            unsafe {
                SelectObject(hdc, fonts.body);
            }
            let mut tm: TEXTMETRICW = unsafe { std::mem::zeroed() };
            unsafe {
                let _ = GetTextMetricsW(hdc, &mut tm);
            }
            let line_height = tm.tmHeight + px(6.0);
            let lines: Vec<Vec<u16>> = wrap(hdc, dialog.message, width - side * 2)
                .into_iter()
                .map(|line| line.encode_utf16().collect())
                .collect();
            let body_height = lines.len() as i32 * line_height;
            let height = header + body_top_gap + body_height + body_gap + button_height + bottom;
            let body_top = header + body_top_gap;

            let mut x = width - side - row_width;
            let y = height - bottom - button_height;
            let buttons = labels
                .into_iter()
                .zip(widths)
                .map(|(label, w)| {
                    let rect = RECT {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + button_height,
                    };
                    x += w + button_gap;
                    ButtonLayout { rect, label }
                })
                .collect();
            unsafe {
                SelectObject(hdc, old);
            }

            Layout {
                scale,
                width,
                height,
                header,
                side,
                close: RECT {
                    left: width - px(CAPTION as f32),
                    top: 0,
                    right: width,
                    bottom: header,
                },
                body_top,
                line_height,
                lines,
                buttons,
                radius: px(ITEM_RADIUS as f32),
                focus_width: (1.25 * scale).round().max(1.0),
            }
        }
    }

    struct State {
        title: Vec<u16>,
        theme: Theme,
        buttons: Vec<Button>,
        layout: Layout,
        fonts: Fonts,
        hover: Hit,
        pressed: Option<usize>,
        focused: usize,
        focus_visible: bool,
        default: usize,
        cancel: usize,
        tracking: bool,
        result: Rc<Cell<Option<usize>>>,
    }

    impl State {
        fn hit(&self, x: i32, y: i32) -> Hit {
            if contains(&self.layout.close, x, y) {
                return Hit::Close;
            }
            for (index, button) in self.layout.buttons.iter().enumerate() {
                if contains(&button.rect, x, y) {
                    return Hit::Button(index);
                }
            }
            Hit::None
        }
    }

    fn contains(rect: &RECT, x: i32, y: i32) -> bool {
        x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
    }

    fn colorref(color: Color) -> u32 {
        u32::from(color.r) | (u32::from(color.g) << 8) | (u32::from(color.b) << 16)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn measure(hdc: HDC, text: &str) -> i32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: `hdc` is live and `units` is a valid slice.
        unsafe {
            let _ = GetTextExtentPoint32W(hdc, &units, &mut size);
        }
        size.cx
    }

    /// Greedy word wrap with a character fallback for words wider than a line.
    fn wrap(hdc: HDC, text: &str, max_width: i32) -> Vec<String> {
        let max_width = max_width.max(1);
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            if paragraph.trim().is_empty() {
                lines.push(String::new());
                continue;
            }
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let candidate = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if measure(hdc, &candidate) <= max_width {
                    line = candidate;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                if measure(hdc, word) <= max_width {
                    line = word.to_owned();
                    continue;
                }
                for ch in word.chars() {
                    let candidate = format!("{line}{ch}");
                    if !line.is_empty() && measure(hdc, &candidate) > max_width {
                        lines.push(std::mem::take(&mut line));
                        line.push(ch);
                    } else {
                        line = candidate;
                    }
                }
            }
            if !line.is_empty() {
                lines.push(line);
            }
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    pub fn show(dialog: &Dialog<'_>, cancel: usize) -> usize {
        let result = Rc::new(Cell::new(None));
        // SAFETY: every Win32 handle and pointer below is used only while it
        // is alive; the window state is freed on WM_NCDESTROY.
        unsafe {
            ensure_class();
            let module = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
            let hinstance = HINSTANCE(module.0);
            let owner = dialog
                .owner
                .map(|hwnd| HWND(hwnd as *mut c_void))
                .filter(|hwnd| IsWindow(*hwnd).as_bool());
            let dpi = match owner {
                Some(hwnd) => GetDpiForWindow(hwnd),
                None => GetDpiForSystem(),
            };
            let dpi = if dpi == 0 { 96 } else { dpi };
            let scale = dpi as f32 / 96.0;

            let screen = GetDC(HWND::default());
            let fonts = Fonts::new(scale);
            let layout = Layout::new(dialog, &fonts, screen, scale);
            let _ = ReleaseDC(HWND::default(), screen);

            let state = Box::new(State {
                title: dialog.title.encode_utf16().collect(),
                theme: dialog.theme.clone(),
                buttons: dialog.buttons.clone(),
                layout,
                fonts,
                hover: Hit::None,
                pressed: None,
                focused: dialog.default,
                focus_visible: false,
                default: dialog.default,
                cancel,
                tracking: false,
                result: result.clone(),
            });
            let width = state.layout.width;
            let height = state.layout.height;
            let title = wide(dialog.title);
            let (x, y) = placement(owner, width, height);
            let state = Box::into_raw(state);
            let ex_style = if owner.is_none() {
                WS_EX_TOOLWINDOW
            } else {
                WINDOW_EX_STYLE(0)
            };
            let created = CreateWindowExW(
                ex_style,
                CLASS_NAME,
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_SYSMENU,
                x,
                y,
                width,
                height,
                owner.unwrap_or_default(),
                HMENU::default(),
                hinstance,
                Some(state as *const c_void),
            );
            let hwnd = match created {
                Ok(hwnd) => hwnd,
                Err(_) => {
                    drop(Box::from_raw(state));
                    return cancel;
                }
            };
            let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
            style_window(hwnd, dialog.theme);
            if let Some(owner) = owner {
                let _ = EnableWindow(owner, BOOL(0));
            }
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);

            let mut msg = MSG::default();
            loop {
                let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if got.0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Some(owner) = owner
                && IsWindow(owner).as_bool()
            {
                let _ = EnableWindow(owner, BOOL(1));
                let _ = SetForegroundWindow(owner);
            }
            result.get().unwrap_or(cancel)
        }
    }

    fn ensure_class() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            // SAFETY: runs once per process before any dialog window exists.
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let cursor = LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default();
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wndproc),
                    hInstance: GetModuleHandleW(PCWSTR::null())
                        .map(|module| HINSTANCE(module.0))
                        .unwrap_or_default(),
                    hCursor: cursor,
                    lpszClassName: CLASS_NAME,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&class);
            }
        });
    }

    fn style_window(hwnd: HWND, theme: &Theme) {
        // SAFETY: `hwnd` is the live dialog window and each value outlives
        // its call.
        unsafe {
            let dark = BOOL(i32::from(theme.is_dark()));
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const BOOL as *const c_void,
                size_of::<BOOL>() as u32,
            );
            let corners = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corners as *const DWM_WINDOW_CORNER_PREFERENCE as *const c_void,
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
            let border = colorref(theme.background);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
            let margins = MARGINS {
                cxLeftWidth: 1,
                cyTopHeight: 1,
                cxRightWidth: 1,
                cyBottomHeight: 1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }

    /// Centre over the owner, or on the monitor under the cursor when there
    /// is none, clamped to its work area.
    fn placement(owner: Option<HWND>, width: i32, height: i32) -> (i32, i32) {
        // SAFETY: the handles come from live windows or the desktop.
        unsafe {
            let (mut x, mut y, monitor) = match owner {
                Some(owner) => {
                    let mut rect = RECT::default();
                    let _ = GetWindowRect(owner, &mut rect);
                    (
                        rect.left + (rect.right - rect.left - width) / 2,
                        rect.top + (rect.bottom - rect.top - height) / 2,
                        MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
                    )
                }
                None => {
                    let mut point = POINT::default();
                    let _ = GetCursorPos(&mut point);
                    let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
                    let mut info = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    let _ = GetMonitorInfoW(monitor, &mut info);
                    let work = info.rcWork;
                    (
                        work.left + (work.right - work.left - width) / 2,
                        work.top + (work.bottom - work.top - height) / 2,
                        monitor,
                    )
                }
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let work = info.rcWork;
                let max_x = (work.right - width).max(work.left);
                let max_y = (work.bottom - height).max(work.top);
                x = x.clamp(work.left, max_x);
                y = y.clamp(work.top, max_y);
            }
            (x, y)
        }
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCREATE {
            // SAFETY: `lparam` is the CREATESTRUCTW of this WM_NCCREATE and
            // `lpCreateParams` is the boxed State from `show`.
            unsafe {
                let create = lparam.0 as *const CREATESTRUCTW;
                if !create.is_null() {
                    let state = (*create).lpCreateParams as isize;
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, state);
                }
            }
            return LRESULT(1);
        }
        // SAFETY: the pointer was stored in WM_NCCREATE and is cleared on
        // WM_NCDESTROY before the box is freed.
        let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut State;
        if pointer.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        let state = unsafe { &mut *pointer };
        match msg {
            WM_PAINT => {
                paint(hwnd, state);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let hit = state.hit(x, y);
                if hit != state.hover {
                    state.hover = hit;
                    invalidate(hwnd);
                }
                if !state.tracking {
                    state.tracking = true;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: `track` is a live TRACKMOUSEEVENT for the call.
                    let _ = unsafe { TrackMouseEvent(&mut track) };
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                state.tracking = false;
                if state.hover != Hit::None {
                    state.hover = Hit::None;
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                match state.hit(x, y) {
                    Hit::Close => return finish(hwnd, state, state.cancel),
                    Hit::Button(index) => {
                        state.pressed = Some(index);
                        state.focused = index;
                        // SAFETY: `hwnd` is the live dialog window.
                        unsafe {
                            SetCapture(hwnd);
                        }
                        invalidate(hwnd);
                    }
                    Hit::None => {
                        if y < state.layout.header {
                            // Drag the frameless window from its caption strip.
                            // SAFETY: `hwnd` is the live dialog window.
                            unsafe {
                                let _ = ReleaseCapture();
                                SendMessageW(
                                    hwnd,
                                    WM_NCLBUTTONDOWN,
                                    WPARAM(HTCAPTION as usize),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if let Some(index) = state.pressed.take() {
                    // SAFETY: the capture was taken on WM_LBUTTONDOWN.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    let x = (lparam.0 & 0xffff) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                    if state.hit(x, y) == Hit::Button(index) {
                        return finish(hwnd, state, index);
                    }
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let key = wparam.0 as u16;
                match key {
                    k if k == VK_RETURN.0 => return finish(hwnd, state, state.default),
                    k if k == VK_ESCAPE.0 => return finish(hwnd, state, state.cancel),
                    k if k == VK_TAB.0 || k == VK_RIGHT.0 || k == VK_LEFT.0 => {
                        let count = state.buttons.len();
                        if count > 1 {
                            let backwards = k == VK_LEFT.0
                                || (k == VK_TAB.0
                                    && (unsafe { GetKeyState(VK_SHIFT.0 as i32) } as u16 & 0x8000)
                                        != 0);
                            state.focused = if backwards {
                                (state.focused + count - 1) % count
                            } else {
                                (state.focused + 1) % count
                            };
                            state.focus_visible = true;
                            invalidate(hwnd);
                        }
                    }
                    k if k == VK_SPACE.0 => return finish(hwnd, state, state.focused),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CLOSE => finish(hwnd, state, state.cancel),
            WM_DESTROY => {
                // SAFETY: ends the modal loop in `show`.
                unsafe {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // SAFETY: the pointer came from Box::into_raw in `show` and
                // is released exactly once here.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    if !pointer.is_null() {
                        drop(Box::from_raw(pointer));
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn invalidate(hwnd: HWND) {
        // SAFETY: `hwnd` is the live dialog window.
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
        }
    }

    fn finish(hwnd: HWND, state: &State, index: usize) -> LRESULT {
        state.result.set(Some(index));
        // SAFETY: `hwnd` is the live dialog window; destroying it ends the
        // modal message loop.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        LRESULT(0)
    }

    /// The caption and body shared by both dialog kinds.
    struct Chrome<'a> {
        title: &'a [u16],
        lines: &'a [Vec<u16>],
        header: i32,
        side: i32,
        close: RECT,
        body_top: i32,
        line_height: i32,
        scale: f32,
        hover_close: bool,
    }

    fn paint_chrome(
        mem: HDC,
        width: i32,
        height: i32,
        theme: &Theme,
        fonts: &Fonts,
        chrome: Chrome<'_>,
    ) {
        // SAFETY: `mem` is the live paint DC and every GDI object is released
        // before returning.
        unsafe {
            fill(mem, 0, 0, width, height, theme.background);

            let old_font = SelectObject(mem, fonts.title);
            SetBkMode(mem, TRANSPARENT);
            let title_color = ensure_contrast(theme.foreground, theme.background, theme.foreground);
            SetTextColor(mem, COLORREF(colorref(title_color)));
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            let _ = GetTextMetricsW(mem, &mut tm);
            let title_y = (chrome.header - tm.tmHeight) / 2;
            let _ = TextOutW(mem, chrome.side, title_y, chrome.title);

            if chrome.hover_close {
                let close = chrome.close;
                fill(
                    mem,
                    close.left,
                    close.top,
                    close.right - close.left,
                    close.bottom - close.top,
                    CLOSE_HOVER,
                );
            }
            let cross = if chrome.hover_close {
                Color::new(255, 255, 255)
            } else {
                let label = theme.background.blend(theme.foreground, LABEL_BLEND);
                ensure_contrast(label, theme.background, theme.foreground)
            };
            draw_cross(mem, &chrome.close, chrome.scale, cross);

            SelectObject(mem, fonts.body);
            let body_color = ensure_contrast(theme.foreground, theme.background, theme.foreground);
            SetTextColor(mem, COLORREF(colorref(body_color)));
            for (index, line) in chrome.lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                let y = chrome.body_top + index as i32 * chrome.line_height;
                let _ = TextOutW(mem, chrome.side, y, line);
            }
            SelectObject(mem, old_font);
        }
    }

    struct ButtonRow<'a> {
        buttons: &'a [ButtonLayout],
        roles: &'a [Button],
        radius: f32,
        focus_width: f32,
        hovered: Option<usize>,
        pressed: Option<usize>,
        focused: usize,
        focus_visible: bool,
    }

    fn paint_buttons(
        mem: HDC,
        bits: *mut u32,
        width: i32,
        height: i32,
        theme: &Theme,
        font: HFONT,
        row: ButtonRow<'_>,
    ) {
        // SAFETY: `mem` is the live paint DC, `bits` is its DIB, and every GDI
        // object is released before returning.
        unsafe {
            // Buttons are blended straight into the DIB so their rounded
            // corners and the focus ring stay antialiased; GDI `RoundRect`
            // draws them as a hard pixel staircase.
            let _ = GdiFlush();
            let r = row.radius;
            for (index, button) in row.buttons.iter().enumerate() {
                let role = row.roles[index].role;
                let hovered = row.hovered == Some(index);
                let pressed = row.pressed == Some(index) && hovered;
                let focused = row.focus_visible && row.focused == index;
                let (fill_color, text_color) =
                    button_colors(theme, role, hovered, pressed, focused);
                let rect = (
                    button.rect.left as f32,
                    button.rect.top as f32,
                    button.rect.right as f32,
                    button.rect.bottom as f32,
                );
                fill_rounded(bits, width, height, rect, r, fill_color);

                if focused {
                    let ring = focus_color(theme, role, fill_color, text_color);
                    let inset = (row.focus_width * 2.0).min(r);
                    let outer = (
                        rect.0 + inset,
                        rect.1 + inset,
                        rect.2 - inset,
                        rect.3 - inset,
                    );
                    let inner_inset = inset + row.focus_width;
                    let inner = (
                        rect.0 + inner_inset,
                        rect.1 + inner_inset,
                        rect.2 - inner_inset,
                        rect.3 - inner_inset,
                    );
                    stroke_rounded(
                        bits,
                        width,
                        height,
                        outer,
                        (r - inset).max(0.0),
                        inner,
                        (r - inner_inset).max(0.0),
                        ring,
                    );
                }
            }

            SelectObject(mem, font);
            for (index, button) in row.buttons.iter().enumerate() {
                let role = row.roles[index].role;
                let hovered = row.hovered == Some(index);
                let pressed = row.pressed == Some(index) && hovered;
                let focused = row.focus_visible && row.focused == index;
                let (_, text_color) = button_colors(theme, role, hovered, pressed, focused);
                SetTextColor(mem, COLORREF(colorref(text_color)));
                let mut size = SIZE::default();
                if !button.label.is_empty() {
                    let _ = GetTextExtentPoint32W(mem, &button.label, &mut size);
                }
                let x = (button.rect.left + button.rect.right - size.cx) / 2;
                let y = (button.rect.top + button.rect.bottom - size.cy) / 2;
                let _ = TextOutW(mem, x, y, &button.label);
            }
        }
    }

    fn paint(hwnd: HWND, state: &mut State) {
        // SAFETY: all GDI objects are created, used and released inside this
        // function; the window is live for the duration of WM_PAINT.
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let width = rect.right.max(1);
            let height = rect.bottom.max(1);
            let mem = CreateCompatibleDC(hdc);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut pixels, None, 0)
                .unwrap_or_default();
            if bitmap.0.is_null() || pixels.is_null() {
                let _ = DeleteDC(mem);
                let _ = EndPaint(hwnd, &ps);
                return;
            }
            let bits = pixels as *mut u32;
            let old_bitmap = SelectObject(mem, bitmap);
            let theme = state.theme.clone();
            let layout = &state.layout;
            paint_chrome(
                mem,
                width,
                height,
                &theme,
                &state.fonts,
                Chrome {
                    title: &state.title,
                    lines: &layout.lines,
                    header: layout.header,
                    side: layout.side,
                    close: layout.close,
                    body_top: layout.body_top,
                    line_height: layout.line_height,
                    scale: layout.scale,
                    hover_close: state.hover == Hit::Close,
                },
            );
            let hovered = match state.hover {
                Hit::Button(index) => Some(index),
                _ => None,
            };
            paint_buttons(
                mem,
                bits,
                width,
                height,
                &theme,
                state.fonts.button,
                ButtonRow {
                    buttons: &layout.buttons,
                    roles: &state.buttons,
                    radius: layout.radius as f32,
                    focus_width: layout.focus_width,
                    hovered,
                    pressed: state.pressed,
                    focused: state.focused,
                    focus_visible: state.focus_visible,
                },
            );

            let _ = BitBlt(hdc, 0, 0, width, height, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bitmap);
            let _ = DeleteObject(HGDIOBJ::from(bitmap));
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
        }
    }

    fn ensure_contrast(fg: Color, bg: Color, preferred: Color) -> Color {
        if fg.contrast(bg) >= MIN_CONTRAST {
            return fg;
        }
        if preferred.contrast(bg) >= MIN_CONTRAST {
            return preferred;
        }
        let white = Color::new(255, 255, 255);
        let black = Color::new(0, 0, 0);
        if white.contrast(bg) >= black.contrast(bg) {
            white
        } else {
            black
        }
    }

    fn button_colors(
        theme: &Theme,
        role: Role,
        hovered: bool,
        pressed: bool,
        focused: bool,
    ) -> (Color, Color) {
        match role {
            Role::Secondary => {
                let amount = if pressed {
                    PRESSED_BLEND
                } else if hovered || focused {
                    ACTIVE_BLEND
                } else {
                    CONTROL_BLEND
                };
                let fill = theme.background.blend(theme.foreground, amount);
                (
                    fill,
                    ensure_contrast(theme.foreground, fill, theme.foreground),
                )
            }
            Role::Primary | Role::Danger => {
                let base = if role == Role::Primary {
                    theme.accent
                } else {
                    theme.danger
                };
                let fill = if pressed {
                    base.blend(theme.background, 0.18)
                } else if hovered {
                    base.blend(theme.foreground, 0.16)
                } else if focused {
                    base.blend(theme.foreground, 0.10)
                } else {
                    base
                };
                let preferred =
                    if fill.contrast(theme.background) >= fill.contrast(theme.foreground) {
                        theme.background
                    } else {
                        theme.foreground
                    };
                let text = ensure_contrast(preferred, fill, preferred);
                (fill, text)
            }
        }
    }

    /// A keyboard focus is an inset hairline, not an outer frame: the button
    /// keeps its shape and the fill already changes to the active blend.
    fn focus_color(theme: &Theme, role: Role, fill: Color, text: Color) -> Color {
        match role {
            Role::Secondary => ensure_contrast(theme.accent, fill, theme.accent),
            Role::Primary | Role::Danger => text,
        }
    }

    /// Signed distance to a rounded rectangle; negative inside. Coordinates
    /// and edges are in physical pixels.
    fn rounded_distance(x: f32, y: f32, rect: (f32, f32, f32, f32), radius: f32) -> f32 {
        let (left, top, right, bottom) = rect;
        let cx = (left + right) * 0.5;
        let cy = (top + bottom) * 0.5;
        let hx = ((right - left) * 0.5 - radius).max(0.0);
        let hy = ((bottom - top) * 0.5 - radius).max(0.0);
        let dx = (x - cx).abs() - hx;
        let dy = (y - cy).abs() - hy;
        let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
        outside + dx.max(dy).min(0.0) - radius
    }

    /// Blend one BGRA pixel of the top-down DIB at `(x, y)`.
    fn blend_pixel(
        bits: *mut u32,
        width: i32,
        height: i32,
        x: i32,
        y: i32,
        color: Color,
        alpha: f32,
    ) {
        if alpha <= 0.0 || x < 0 || y < 0 || x >= width || y >= height {
            return;
        }
        // SAFETY: the bounds check above keeps the offset inside the DIB,
        // which is `width * height` pixels and lives for this paint.
        let pixel = unsafe { &mut *bits.add((y * width + x) as usize) };
        let dst = *pixel;
        let a = alpha.min(1.0);
        let mix = |from: u32, to: u8| -> u32 {
            (from as f32 + (to as f32 - from as f32) * a)
                .round()
                .clamp(0.0, 255.0) as u32
        };
        let r = mix((dst >> 16) & 0xff, color.r);
        let g = mix((dst >> 8) & 0xff, color.g);
        let b = mix(dst & 0xff, color.b);
        *pixel = (r << 16) | (g << 8) | b;
    }

    fn fill_rounded(
        bits: *mut u32,
        width: i32,
        height: i32,
        rect: (f32, f32, f32, f32),
        radius: f32,
        color: Color,
    ) {
        let x0 = (rect.0.floor() as i32).max(0);
        let y0 = (rect.1.floor() as i32).max(0);
        let x1 = (rect.2.ceil() as i32).min(width);
        let y1 = (rect.3.ceil() as i32).min(height);
        for y in y0..y1 {
            for x in x0..x1 {
                let distance = rounded_distance(x as f32 + 0.5, y as f32 + 0.5, rect, radius);
                blend_pixel(
                    bits,
                    width,
                    height,
                    x,
                    y,
                    color,
                    (0.5 - distance).clamp(0.0, 1.0),
                );
            }
        }
    }

    /// The band between `outer` and `inner` (the button plus a gap).
    #[allow(clippy::too_many_arguments)]
    fn stroke_rounded(
        bits: *mut u32,
        width: i32,
        height: i32,
        outer: (f32, f32, f32, f32),
        outer_radius: f32,
        inner: (f32, f32, f32, f32),
        inner_radius: f32,
        color: Color,
    ) {
        let x0 = (outer.0.floor() as i32).max(0);
        let y0 = (outer.1.floor() as i32).max(0);
        let x1 = (outer.2.ceil() as i32).min(width);
        let y1 = (outer.3.ceil() as i32).min(height);
        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let outer_alpha =
                    (0.5 - rounded_distance(px, py, outer, outer_radius)).clamp(0.0, 1.0);
                if outer_alpha <= 0.0 {
                    continue;
                }
                let inner_alpha =
                    (0.5 - rounded_distance(px, py, inner, inner_radius)).clamp(0.0, 1.0);
                blend_pixel(
                    bits,
                    width,
                    height,
                    x,
                    y,
                    color,
                    outer_alpha * (1.0 - inner_alpha),
                );
            }
        }
    }

    fn fill(hdc: HDC, x: i32, y: i32, width: i32, height: i32, color: Color) {
        let rect = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        // SAFETY: `hdc` is live and the brush is released after the fill.
        unsafe {
            let brush = CreateSolidBrush(COLORREF(colorref(color)));
            FillRect(hdc, &rect, brush);
            let _ = DeleteObject(HGDIOBJ::from(brush));
        }
    }

    fn draw_cross(hdc: HDC, rect: &RECT, scale: f32, color: Color) {
        let half = (5.0 * scale).round().max(1.0) as i32;
        let cx = (rect.left + rect.right) / 2;
        let cy = (rect.top + rect.bottom) / 2;
        let stroke = (1.4 * scale).round().max(1.0) as i32;
        // SAFETY: `hdc` is live; the pen is deselected and released before
        // returning.
        unsafe {
            let pen = CreatePen(PS_SOLID, stroke, COLORREF(colorref(color)));
            let old = SelectObject(hdc, pen);
            let _ = MoveToEx(hdc, cx - half, cy - half, None);
            let _ = LineTo(hdc, cx + half, cy + half);
            let _ = MoveToEx(hdc, cx + half, cy - half, None);
            let _ = LineTo(hdc, cx - half, cy + half);
            SelectObject(hdc, old);
            let _ = DeleteObject(HGDIOBJ::from(pen));
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum ListHit {
        None,
        Close,
        Button(usize),
        Row(usize),
    }

    struct ListLayout {
        scale: f32,
        width: i32,
        height: i32,
        header: i32,
        side: i32,
        close: RECT,
        body_top: i32,
        line_height: i32,
        lines: Vec<Vec<u16>>,
        row_rects: Vec<RECT>,
        scrollbar_track: Option<RECT>,
        buttons: Vec<ButtonLayout>,
        radius: i32,
        row_radius: i32,
        focus_width: f32,
        row_side: i32,
    }

    impl ListLayout {
        fn new(dialog: &ListDialog<'_>, fonts: &Fonts, hdc: HDC, scale: f32) -> ListLayout {
            let px = |logical: f32| (logical * scale).round().max(0.0) as i32;
            let header = px(HEADER as f32);
            let side = px(SIDE as f32);
            let body_top_gap = px(BODY_TOP as f32);
            let body_gap = px(BODY_GAP as f32);
            let bottom = px(BOTTOM as f32);
            let button_height = px(BUTTON_HEIGHT as f32);
            let button_gap = px(BUTTON_GAP as f32);
            let button_pad = px(BUTTON_PAD as f32);
            let button_min = px(BUTTON_MIN as f32);

            let old = unsafe { SelectObject(hdc, fonts.button) };
            let mut labels = Vec::with_capacity(dialog.buttons.len());
            let mut widths = Vec::with_capacity(dialog.buttons.len());
            for button in &dialog.buttons {
                let label: Vec<u16> = button.label.encode_utf16().collect();
                let mut size = SIZE::default();
                if !label.is_empty() {
                    unsafe {
                        let _ = GetTextExtentPoint32W(hdc, &label, &mut size);
                    }
                }
                widths.push((size.cx + button_pad * 2).max(button_min));
                labels.push(label);
            }
            let gaps = button_gap * dialog.buttons.len().saturating_sub(1) as i32;
            let row_width: i32 = widths.iter().sum::<i32>() + gaps;
            let width = px(LIST_WIDTH as f32).max(row_width + side * 2);

            unsafe {
                SelectObject(hdc, fonts.body);
            }
            let mut tm: TEXTMETRICW = unsafe { std::mem::zeroed() };
            unsafe {
                let _ = GetTextMetricsW(hdc, &mut tm);
            }
            let line_height = tm.tmHeight + px(6.0);
            let lines: Vec<Vec<u16>> = if dialog.message.is_empty() {
                Vec::new()
            } else {
                wrap(hdc, dialog.message, width - side * 2)
                    .into_iter()
                    .map(|line| line.encode_utf16().collect())
                    .collect()
            };
            let body_height = lines.len() as i32 * line_height;
            let visible = dialog.rows.len().min(LIST_MAX_ROWS);
            let row_height = px(ROW_HEIGHT as f32);
            let row_gap = px(ROW_GAP as f32);
            let list_height = if visible == 0 {
                0
            } else {
                visible as i32 * row_height + (visible as i32 - 1) * row_gap
            };
            let message_gap = if lines.is_empty() || list_height == 0 {
                0
            } else {
                body_gap
            };
            let body_top = header + body_top_gap;
            let list_top = body_top + body_height + message_gap;
            let height = list_top + list_height + body_gap + button_height + bottom;

            let mut x = width - side - row_width;
            let y = height - bottom - button_height;
            let buttons = labels
                .into_iter()
                .zip(widths)
                .map(|(label, w)| {
                    let rect = RECT {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + button_height,
                    };
                    x += w + button_gap;
                    ButtonLayout { rect, label }
                })
                .collect();

            let scrollbar = dialog.rows.len() > visible && visible > 0;
            let list_right = if scrollbar {
                width - side - px(10.0)
            } else {
                width - side
            };
            let row_rects: Vec<RECT> = (0..visible)
                .map(|slot| {
                    let top = list_top + slot as i32 * (row_height + row_gap);
                    RECT {
                        left: side,
                        top,
                        right: list_right,
                        bottom: top + row_height,
                    }
                })
                .collect();
            let scrollbar_track = scrollbar.then(|| {
                let track_width = px(4.0).max(1);
                RECT {
                    left: width - side - track_width,
                    top: list_top,
                    right: width - side,
                    bottom: list_top + list_height,
                }
            });
            unsafe {
                SelectObject(hdc, old);
            }

            ListLayout {
                scale,
                width,
                height,
                header,
                side,
                close: RECT {
                    left: width - px(CAPTION as f32),
                    top: 0,
                    right: width,
                    bottom: header,
                },
                body_top,
                line_height,
                lines,
                row_rects,
                scrollbar_track,
                buttons,
                radius: px(ITEM_RADIUS as f32),
                row_radius: px(ITEM_RADIUS as f32),
                focus_width: (1.25 * scale).round().max(1.0),
                row_side: px(ROW_SIDE as f32),
            }
        }
    }

    struct ListState {
        title: Vec<u16>,
        theme: Theme,
        rows: Vec<ListRow>,
        buttons: Vec<Button>,
        layout: ListLayout,
        fonts: Fonts,
        view: ListView,
        hover: ListHit,
        pressed: Option<usize>,
        focused: usize,
        focus_visible: bool,
        default: usize,
        cancel: usize,
        tracking: bool,
        result: Rc<Cell<Option<ListResult>>>,
    }

    impl ListState {
        fn hit(&self, x: i32, y: i32) -> ListHit {
            if contains(&self.layout.close, x, y) {
                return ListHit::Close;
            }
            for (index, button) in self.layout.buttons.iter().enumerate() {
                if contains(&button.rect, x, y) {
                    return ListHit::Button(index);
                }
            }
            for (slot, rect) in self.layout.row_rects.iter().enumerate() {
                if contains(rect, x, y)
                    && let Some(row) = self.view.row_at(slot)
                {
                    return ListHit::Row(row);
                }
            }
            ListHit::None
        }
    }

    fn ellipsize(hdc: HDC, text: &str, max_width: i32) -> String {
        if text.is_empty() || measure(hdc, text) <= max_width {
            return text.to_owned();
        }
        let mut out = String::new();
        for ch in text.chars() {
            let candidate = format!("{out}{ch}…");
            if measure(hdc, &candidate) > max_width {
                break;
            }
            out.push(ch);
        }
        out.push('…');
        out
    }

    fn ensure_list_class() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            // SAFETY: runs once per process before any list dialog exists.
            unsafe {
                let cursor = LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default();
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(list_wndproc),
                    hInstance: GetModuleHandleW(PCWSTR::null())
                        .map(|module| HINSTANCE(module.0))
                        .unwrap_or_default(),
                    hCursor: cursor,
                    lpszClassName: LIST_CLASS_NAME,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&class);
            }
        });
    }

    pub fn show_list(dialog: &ListDialog<'_>, cancel: usize) -> ListResult {
        let fallback = ListResult {
            button: dialog.default,
            row: (!dialog.rows.is_empty()).then_some(0),
        };
        let result = Rc::new(Cell::new(None));
        // SAFETY: every Win32 handle and pointer below is used only while it
        // is alive; the window state is freed on WM_NCDESTROY.
        unsafe {
            ensure_class();
            ensure_list_class();
            let module = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
            let hinstance = HINSTANCE(module.0);
            let owner = dialog
                .owner
                .map(|hwnd| HWND(hwnd as *mut c_void))
                .filter(|hwnd| IsWindow(*hwnd).as_bool());
            let dpi = match owner {
                Some(hwnd) => GetDpiForWindow(hwnd),
                None => GetDpiForSystem(),
            };
            let dpi = if dpi == 0 { 96 } else { dpi };
            let scale = dpi as f32 / 96.0;

            let screen = GetDC(HWND::default());
            let fonts = Fonts::new(scale);
            let layout = ListLayout::new(dialog, &fonts, screen, scale);
            let _ = ReleaseDC(HWND::default(), screen);

            let view = ListView::new(dialog.rows.len(), dialog.rows.len().min(LIST_MAX_ROWS));
            let state = Box::new(ListState {
                title: dialog.title.encode_utf16().collect(),
                theme: dialog.theme.clone(),
                rows: dialog.rows.clone(),
                buttons: dialog.buttons.clone(),
                layout,
                fonts,
                view,
                hover: ListHit::None,
                pressed: None,
                focused: dialog.default,
                focus_visible: false,
                default: dialog.default,
                cancel,
                tracking: false,
                result: result.clone(),
            });
            let width = state.layout.width;
            let height = state.layout.height;
            let title = wide(dialog.title);
            let (x, y) = placement(owner, width, height);
            let state = Box::into_raw(state);
            let ex_style = if owner.is_none() {
                WS_EX_TOOLWINDOW
            } else {
                WINDOW_EX_STYLE(0)
            };
            let created = CreateWindowExW(
                ex_style,
                LIST_CLASS_NAME,
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_SYSMENU,
                x,
                y,
                width,
                height,
                owner.unwrap_or_default(),
                HMENU::default(),
                hinstance,
                Some(state as *const c_void),
            );
            let hwnd = match created {
                Ok(hwnd) => hwnd,
                Err(_) => {
                    drop(Box::from_raw(state));
                    return fallback;
                }
            };
            let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
            style_window(hwnd, dialog.theme);
            if let Some(owner) = owner {
                let _ = EnableWindow(owner, BOOL(0));
            }
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);

            let mut msg = MSG::default();
            loop {
                let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if got.0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Some(owner) = owner
                && IsWindow(owner).as_bool()
            {
                let _ = EnableWindow(owner, BOOL(1));
                let _ = SetForegroundWindow(owner);
            }
            result.get().unwrap_or(fallback)
        }
    }

    unsafe extern "system" fn list_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCREATE {
            // SAFETY: `lparam` is the CREATESTRUCTW of this WM_NCCREATE and
            // `lpCreateParams` is the boxed ListState from `show_list`.
            unsafe {
                let create = lparam.0 as *const CREATESTRUCTW;
                if !create.is_null() {
                    let state = (*create).lpCreateParams as isize;
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, state);
                }
            }
            return LRESULT(1);
        }
        // SAFETY: the pointer was stored in WM_NCCREATE and is cleared on
        // WM_NCDESTROY before the box is freed.
        let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut ListState;
        if pointer.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        let state = unsafe { &mut *pointer };
        match msg {
            WM_PAINT => {
                paint_list(hwnd, state);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let hit = state.hit(x, y);
                if hit != state.hover {
                    state.hover = hit;
                    invalidate(hwnd);
                }
                if !state.tracking {
                    state.tracking = true;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: `track` is a live TRACKMOUSEEVENT for the call.
                    let _ = unsafe { TrackMouseEvent(&mut track) };
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                state.tracking = false;
                if state.hover != ListHit::None {
                    state.hover = ListHit::None;
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                match state.hit(x, y) {
                    ListHit::Close => return finish_list(hwnd, state, state.cancel),
                    ListHit::Button(index) => {
                        state.pressed = Some(index);
                        state.focused = index;
                        // SAFETY: `hwnd` is the live list dialog window.
                        unsafe {
                            SetCapture(hwnd);
                        }
                        invalidate(hwnd);
                    }
                    ListHit::Row(row) => {
                        state.view.select(row);
                        state.hover = ListHit::Row(row);
                        invalidate(hwnd);
                    }
                    ListHit::None => {
                        if y < state.layout.header {
                            // Drag the frameless window from its caption strip.
                            // SAFETY: `hwnd` is the live list dialog window.
                            unsafe {
                                let _ = ReleaseCapture();
                                SendMessageW(
                                    hwnd,
                                    WM_NCLBUTTONDOWN,
                                    WPARAM(HTCAPTION as usize),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if let Some(index) = state.pressed.take() {
                    // SAFETY: the capture was taken on WM_LBUTTONDOWN.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    let x = (lparam.0 & 0xffff) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                    if state.hit(x, y) == ListHit::Button(index) {
                        return finish_list(hwnd, state, index);
                    }
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xffff) as i16 as i32;
                let steps = -(delta / 120) as isize;
                if steps != 0 {
                    state.view.scroll_by(steps);
                    state.hover = ListHit::None;
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let key = wparam.0 as u16;
                let mut changed = true;
                match key {
                    k if k == VK_UP.0 => state.view.move_by(-1),
                    k if k == VK_DOWN.0 => state.view.move_by(1),
                    k if k == VK_HOME.0 => state.view.home(),
                    k if k == VK_END.0 => state.view.end(),
                    k if k == VK_PRIOR.0 => state.view.page(-1),
                    k if k == VK_NEXT.0 => state.view.page(1),
                    k if k == VK_RETURN.0 => return finish_list(hwnd, state, state.default),
                    k if k == VK_ESCAPE.0 => return finish_list(hwnd, state, state.cancel),
                    k if k == VK_SPACE.0 => return finish_list(hwnd, state, state.focused),
                    k if k == VK_TAB.0 || k == VK_RIGHT.0 || k == VK_LEFT.0 => {
                        let count = state.buttons.len();
                        if count > 1 {
                            let backwards = k == VK_LEFT.0
                                || (k == VK_TAB.0
                                    && (unsafe { GetKeyState(VK_SHIFT.0 as i32) } as u16 & 0x8000)
                                        != 0);
                            state.focused = if backwards {
                                (state.focused + count - 1) % count
                            } else {
                                (state.focused + 1) % count
                            };
                            state.focus_visible = true;
                        }
                    }
                    _ => changed = false,
                }
                if changed {
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_CLOSE => finish_list(hwnd, state, state.cancel),
            WM_DESTROY => {
                // SAFETY: ends the modal loop in `show_list`.
                unsafe {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // SAFETY: the pointer came from Box::into_raw in `show_list`
                // and is released exactly once here.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    if !pointer.is_null() {
                        drop(Box::from_raw(pointer));
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn finish_list(hwnd: HWND, state: &ListState, button: usize) -> LRESULT {
        state.result.set(Some(ListResult {
            button,
            row: state.view.selected(),
        }));
        // SAFETY: `hwnd` is the live list dialog window; destroying it ends
        // the modal message loop.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        LRESULT(0)
    }

    fn row_fill(theme: &Theme, selected: bool, hovered: bool) -> Color {
        if selected {
            theme.background.blend(theme.foreground, ACTIVE_BLEND)
        } else if hovered {
            theme.background.blend(theme.foreground, SURFACE_BLEND)
        } else {
            theme.background
        }
    }

    fn paint_list(hwnd: HWND, state: &mut ListState) {
        // SAFETY: all GDI objects are created, used and released inside this
        // function; the window is live for the duration of WM_PAINT.
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let width = rect.right.max(1);
            let height = rect.bottom.max(1);
            let mem = CreateCompatibleDC(hdc);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut pixels, None, 0)
                .unwrap_or_default();
            if bitmap.0.is_null() || pixels.is_null() {
                let _ = DeleteDC(mem);
                let _ = EndPaint(hwnd, &ps);
                return;
            }
            let bits = pixels as *mut u32;
            let old_bitmap = SelectObject(mem, bitmap);
            let theme = state.theme.clone();
            let layout = &state.layout;

            paint_chrome(
                mem,
                width,
                height,
                &theme,
                &state.fonts,
                Chrome {
                    title: &state.title,
                    lines: &layout.lines,
                    header: layout.header,
                    side: layout.side,
                    close: layout.close,
                    body_top: layout.body_top,
                    line_height: layout.line_height,
                    scale: layout.scale,
                    hover_close: state.hover == ListHit::Close,
                },
            );

            let _ = GdiFlush();
            for (slot, row_rect) in layout.row_rects.iter().enumerate() {
                let Some(row) = state.view.row_at(slot) else {
                    continue;
                };
                let selected = state.view.selected() == Some(row);
                let hovered = state.hover == ListHit::Row(row);
                if selected || hovered {
                    let color = row_fill(&theme, selected, hovered);
                    let inset = (layout.row_side / 2) as f32;
                    let rounded = (
                        row_rect.left as f32 + inset,
                        row_rect.top as f32,
                        row_rect.right as f32 - inset,
                        row_rect.bottom as f32,
                    );
                    fill_rounded(
                        bits,
                        width,
                        height,
                        rounded,
                        layout.row_radius as f32,
                        color,
                    );
                }
            }
            if let Some(track) = layout.scrollbar_track {
                let track_w = (track.right - track.left) as f32;
                let track_radius = track_w / 2.0;
                let track_f = (
                    track.left as f32,
                    track.top as f32,
                    track.right as f32,
                    track.bottom as f32,
                );
                fill_rounded(
                    bits,
                    width,
                    height,
                    track_f,
                    track_radius,
                    theme.background.blend(theme.foreground, 0.08),
                );
                let track_height = (track.bottom - track.top) as f32;
                let total = state.rows.len().max(1) as f32;
                let visible = state.view.visible() as f32;
                let min_thumb = (layout.scale * 18.0).max(1.0);
                let thumb_height = (track_height * visible / total)
                    .clamp(min_thumb.min(track_height), track_height);
                let max_offset = state.view.max_offset().max(1) as f32;
                let thumb_top = track.top as f32
                    + (track_height - thumb_height) * (state.view.offset() as f32 / max_offset);
                let thumb = (
                    track.left as f32,
                    thumb_top,
                    track.right as f32,
                    thumb_top + thumb_height,
                );
                fill_rounded(
                    bits,
                    width,
                    height,
                    thumb,
                    track_radius,
                    theme.background.blend(theme.foreground, 0.40),
                );
            }

            let px = |logical: f32| (logical * layout.scale).round() as i32;
            for (slot, row_rect) in layout.row_rects.iter().enumerate() {
                let Some(row_index) = state.view.row_at(slot) else {
                    continue;
                };
                let row = &state.rows[row_index];
                let selected = state.view.selected() == Some(row_index);
                let hovered = state.hover == ListHit::Row(row_index);
                let fill = row_fill(&theme, selected, hovered);
                let title_color = ensure_contrast(theme.foreground, fill, theme.foreground);
                let status_color = ensure_contrast(
                    theme.background.blend(theme.foreground, LABEL_BLEND),
                    fill,
                    theme.foreground,
                );
                let muted = ensure_contrast(
                    theme.background.blend(theme.foreground, MUTED_BLEND),
                    fill,
                    theme.foreground,
                );
                SelectObject(mem, state.fonts.small);
                SetTextColor(mem, COLORREF(colorref(status_color)));
                let status = ellipsize(
                    mem,
                    &row.status,
                    (row_rect.right - row_rect.left - layout.row_side * 2).max(1),
                );
                let status_w = measure(mem, &status);
                let status_x = row_rect.right - layout.row_side - status_w;
                let status_units: Vec<u16> = status.encode_utf16().collect();
                let _ = TextOutW(mem, status_x, row_rect.top + px(15.0), &status_units);

                let text_left = row_rect.left + layout.row_side;
                let text_max = (status_x - px(10.0) - text_left).max(1);

                SelectObject(mem, state.fonts.row);
                SetTextColor(mem, COLORREF(colorref(title_color)));
                let title = ellipsize(mem, &row.title, text_max);
                let title_units: Vec<u16> = title.encode_utf16().collect();
                let _ = TextOutW(mem, text_left, row_rect.top + px(6.0), &title_units);

                SelectObject(mem, state.fonts.small);
                SetTextColor(mem, COLORREF(colorref(muted)));
                let subtitle = ellipsize(mem, &row.subtitle, text_max);
                let subtitle_units: Vec<u16> = subtitle.encode_utf16().collect();
                let _ = TextOutW(mem, text_left, row_rect.top + px(25.0), &subtitle_units);
            }

            let hovered = match state.hover {
                ListHit::Button(index) => Some(index),
                _ => None,
            };
            paint_buttons(
                mem,
                bits,
                width,
                height,
                &theme,
                state.fonts.button,
                ButtonRow {
                    buttons: &layout.buttons,
                    roles: &state.buttons,
                    radius: layout.radius as f32,
                    focus_width: layout.focus_width,
                    hovered,
                    pressed: state.pressed,
                    focused: state.focused,
                    focus_visible: state.focus_visible,
                },
            );

            let _ = BitBlt(hdc, 0, 0, width, height, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bitmap);
            let _ = DeleteObject(HGDIOBJ::from(bitmap));
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Color, ListRow, ListView, Theme};

    #[test]
    fn blend_reaches_both_ends() {
        let dark = Color::hex(0x282a36);
        let light = Color::hex(0xf8f8f2);
        assert_eq!(dark.blend(light, 0.0), dark);
        assert_eq!(dark.blend(light, 1.0), light);
        assert_eq!(dark.blend(light, 0.5), Color::new(144, 145, 148));
    }

    #[test]
    fn themes_keep_readable_contrast() {
        let dark = Theme::dracula();
        assert!(dark.is_dark());
        assert!(dark.background.contrast(dark.foreground) > 7.0);
        let light = Theme {
            background: Color::hex(0xfafafa),
            foreground: Color::hex(0x1f2328),
            ..Theme::dracula()
        };
        assert!(!light.is_dark());
        assert!(light.background.contrast(light.foreground) > 7.0);
    }

    #[test]
    fn list_view_selection_moves_clamps_and_follows() {
        let mut view = ListView::new(10, 4);
        assert_eq!(view.selected(), Some(0));
        assert_eq!(view.range(), 0..4);
        view.move_by(-1);
        assert_eq!(view.selected(), Some(0));
        view.move_by(5);
        assert_eq!(view.selected(), Some(5));
        assert_eq!(view.offset(), 2);
        assert_eq!(view.range(), 2..6);
        view.end();
        assert_eq!(view.selected(), Some(9));
        assert_eq!(view.offset(), 6);
        view.home();
        assert_eq!(view.selected(), Some(0));
        assert_eq!(view.offset(), 0);
        view.page(1);
        assert_eq!(view.selected(), Some(4));
        assert_eq!(view.offset(), 1);
        view.scroll_by(10);
        assert_eq!(view.offset(), 6);
        assert_eq!(view.selected(), Some(4));
        view.scroll_by(-10);
        assert_eq!(view.offset(), 0);
    }

    #[test]
    fn list_view_handles_empty_and_short_lists() {
        let mut empty = ListView::new(0, 4);
        assert!(empty.is_empty());
        assert_eq!(empty.selected(), None);
        assert_eq!(empty.row_at(0), None);
        assert_eq!(empty.range(), 0..0);
        empty.move_by(1);
        assert_eq!(empty.selected(), None);

        let mut short = ListView::new(2, 5);
        assert_eq!(short.offset(), 0);
        assert_eq!(short.max_offset(), 0);
        assert_eq!(short.len(), 2);
        assert_eq!(short.row_at(0), Some(0));
        assert_eq!(short.row_at(1), Some(1));
        assert_eq!(short.row_at(2), None);
        short.end();
        assert_eq!(short.selected(), Some(1));
        short.select(99);
        assert_eq!(short.selected(), Some(1));

        let mut scrolled = ListView::new(10, 4);
        scrolled.scroll_by(3);
        assert_eq!(scrolled.selected(), Some(0));
        assert_eq!(scrolled.row_at(0), Some(3));
        scrolled.select(5);
        assert_eq!(scrolled.offset(), 3);
        scrolled.select(9);
        assert_eq!(scrolled.offset(), 6);

        let row = ListRow::new("Agent", "AI agent", "installed");
        assert_eq!(row.title, "Agent");
        assert_eq!(row.subtitle, "AI agent");
        assert_eq!(row.status, "installed");
    }
}
