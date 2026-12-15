//! Platform-independent session logic for tking.
//!
//! This crate must not import OS APIs; platform behaviour enters through
//! traits defined here (see `docs/architecture.md`).
//!
//! It owns a [`vt::Terminal`](tking_vt_sys::Terminal) and drives it from
//! pty output, and will later own selection and scrollback.

pub mod clipboard;
pub mod config;
pub mod extension;
pub mod input;
pub mod json;
pub mod layout;
pub mod links;
pub mod pty;
pub mod session;
pub mod state;
pub mod suggest;
pub mod theme;
pub mod update;

pub use clipboard::{Access, Clipboard, ClipboardPolicy};
pub use config::{
    Action, Binding, Config, ConfigError, ConfigLoad, FontFeature, NotifyPolicy, SearchDirection,
};
pub use extension::{
    API_VERSION, Catalog, Entry, Manifest, Permission, Surface, SurfaceRef, allows, known_method,
    parse_catalog, parse_manifest, parse_surface_name,
};
pub use input::KeyInput;
pub use json::Value;
pub use layout::{
    CloseEffect, PaneId, Rect, RestoredWorkspace, SplitAxis, SplitDirection, SplitTree, Tab,
    TabSnapshot, TreeShape, Workspace, WorkspaceSnapshot,
};
pub use pty::{CommandSpec, Pty, PtySize, PtySystem};
pub use session::{PromptMark, PromptMarkKind, SearchProgress, Session, SessionEvent};
pub use state::{AppState, WindowGeometry, WorkArea};
pub use suggest::{Suggestion, Suggestions, TERMINAL_CONTEXT};
pub use theme::{
    DEFAULT_THEME, Theme, builtin as builtin_theme, builtin_names as theme_names, parse_color,
    user_names as user_theme_names,
};
pub use tking_vt_sys::{
    GhosttyImageLayer, GhosttyKey, GhosttyMods, Image, ImagePlacement, KeyAction, ProgressState,
    PromptStep,
};
pub use update::{Asset, Release, Version, checksum_for, parse_release, release_tag};
