//! Incremental search over the terminal's active screen and scrollback.
//!
//! A [`Search`] borrows its terminal (the library registers it with the
//! terminal so the two may be freed in either order) and never reads the
//! terminal except in [`Search::feed`], [`Search::run`] and the two selection
//! calls. That is what lets a find bar spread a large scrollback scan over
//! several frames: [`Search::tick`] works only on data the search already
//! copied.

use crate::ffi::*;
use crate::terminal::Terminal;
use crate::{Error, GHOSTTY_NO_VALUE, GHOSTTY_OUT_OF_SPACE, GHOSTTY_SUCCESS, Result, check};

/// Progress state of a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchStatus {
    /// [`Search::tick`] can make progress without terminal access.
    Running,
    /// Blocked until [`Search::feed`]; also the state right after a needle is
    /// set, before the search has seen the terminal.
    FeedRequired,
    /// Caught up with the terminal as of the last feed.
    Complete,
}

impl From<GhosttySearchStatus> for SearchStatus {
    fn from(status: GhosttySearchStatus) -> SearchStatus {
        match status {
            GhosttySearchStatus::Running => SearchStatus::Running,
            GhosttySearchStatus::FeedRequired => SearchStatus::FeedRequired,
            GhosttySearchStatus::Complete => SearchStatus::Complete,
        }
    }
}

/// An owned search bound to a terminal.
pub struct Search {
    handle: GhosttySearch,
}

impl Search {
    /// Create an idle search bound to `terminal`.
    pub fn new(terminal: &Terminal) -> Result<Search> {
        let mut handle: GhosttySearch = std::ptr::null_mut();
        check(
            // SAFETY: the terminal is valid and `handle` is an out pointer.
            unsafe { ghostty_search_new(std::ptr::null(), &mut handle, terminal.raw()) },
            "ghostty_search_new",
        )?;
        if handle.is_null() {
            return Err(Error {
                code: GHOSTTY_NO_VALUE,
                context: "ghostty_search_new returned a null handle",
            });
        }
        Ok(Search { handle })
    }

    /// Set the needle, restarting the search unless it is unchanged.
    ///
    /// The bytes are copied by the library. An empty needle returns the
    /// search to idle and drops every result. This touches the terminal, so
    /// it must not run while another borrow of the same terminal is alive.
    pub fn set_needle(&mut self, needle: &str) -> Result<()> {
        let value = GhosttyString {
            ptr: needle.as_ptr(),
            len: needle.len(),
        };
        check(
            // SAFETY: the handle is valid; the option reads a `GhosttyString*`
            // and copies it during the call.
            unsafe {
                ghostty_search_set(
                    self.handle,
                    GhosttySearchOption::Needle,
                    (&value as *const GhosttyString).cast(),
                )
            },
            "ghostty_search_set(Needle)",
        )
    }

    /// Read the terminal and catch the search up with it.
    pub fn feed(&mut self) -> Result<()> {
        check(
            // SAFETY: the handle is valid.
            unsafe { ghostty_search_feed(self.handle) },
            "ghostty_search_feed",
        )
    }

    /// Make a bounded amount of progress without reading the terminal.
    pub fn tick(&mut self) -> Result<SearchStatus> {
        let mut status = GhosttySearchStatus::Complete;
        check(
            // SAFETY: the handle is valid; `status` is an out pointer.
            unsafe { ghostty_search_tick(self.handle, &mut status) },
            "ghostty_search_tick",
        )?;
        Ok(status.into())
    }

    /// Feed and tick until the search is caught up; blocks on large history.
    pub fn run(&mut self) -> Result<()> {
        check(
            // SAFETY: the handle is valid.
            unsafe { ghostty_search_run(self.handle) },
            "ghostty_search_run",
        )
    }

    /// Current progress state.
    pub fn status(&self) -> Result<SearchStatus> {
        let mut status = GhosttySearchStatus::Complete;
        check(
            // SAFETY: the handle is valid; `status` is an out pointer.
            unsafe {
                ghostty_search_get(
                    self.handle,
                    GhosttySearchData::Status,
                    (&mut status as *mut GhosttySearchStatus).cast(),
                )
            },
            "ghostty_search_get(Status)",
        )?;
        Ok(status.into())
    }

    /// Total matches found so far on the active screen.
    pub fn total(&self) -> Result<usize> {
        let mut total = 0usize;
        check(
            // SAFETY: the handle is valid; `total` is an out pointer.
            unsafe {
                ghostty_search_get(
                    self.handle,
                    GhosttySearchData::TotalMatches,
                    (&mut total as *mut usize).cast(),
                )
            },
            "ghostty_search_get(TotalMatches)",
        )?;
        Ok(total)
    }

    /// Index of the selected match, 0 being the newest.
    pub fn selected_index(&self) -> Result<Option<usize>> {
        let mut index = 0usize;
        let code = unsafe {
            // SAFETY: the handle is valid; `index` is an out pointer.
            ghostty_search_get(
                self.handle,
                GhosttySearchData::SelectedIndex,
                (&mut index as *mut usize).cast(),
            )
        };
        match code {
            GHOSTTY_SUCCESS => Ok(Some(index)),
            GHOSTTY_NO_VALUE => Ok(None),
            other => Err(Error {
                code: other,
                context: "ghostty_search_get(SelectedIndex)",
            }),
        }
    }

    /// Select the next match toward older content, wrapping at the oldest.
    ///
    /// Returns `false` when there is no match to select.
    pub fn select_next(&mut self) -> Result<bool> {
        self.select(ghostty_search_select_next, "ghostty_search_select_next")
    }

    /// Select the previous match toward newer content, wrapping at the newest.
    pub fn select_prev(&mut self) -> Result<bool> {
        self.select(ghostty_search_select_prev, "ghostty_search_select_prev")
    }

    fn select(
        &mut self,
        function: unsafe extern "C" fn(GhosttySearch) -> GhosttyResult,
        context: &'static str,
    ) -> Result<bool> {
        let code = unsafe {
            // SAFETY: the handle is valid.
            function(self.handle)
        };
        match code {
            GHOSTTY_SUCCESS => Ok(true),
            GHOSTTY_NO_VALUE => Ok(false),
            other => Err(Error {
                code: other,
                context,
            }),
        }
    }

    /// The selected match, an untracked snapshot valid until the next
    /// mutating terminal call.
    pub fn selected_match(&self) -> Result<Option<GhosttySelection>> {
        let mut selection = GhosttySelection {
            start: GhosttyGridRef {
                node: std::ptr::null_mut(),
                x: 0,
                y: 0,
            },
            end: GhosttyGridRef {
                node: std::ptr::null_mut(),
                x: 0,
                y: 0,
            },
            rectangle: false,
        };
        let code = unsafe {
            // SAFETY: the handle is valid; `selection` is an out pointer.
            ghostty_search_get(
                self.handle,
                GhosttySearchData::SelectedMatch,
                (&mut selection as *mut GhosttySelection).cast(),
            )
        };
        match code {
            GHOSTTY_SUCCESS => Ok(Some(selection)),
            GHOSTTY_NO_VALUE => Ok(None),
            other => Err(Error {
                code: other,
                context: "ghostty_search_get(SelectedMatch)",
            }),
        }
    }

    /// Matches on the pages covering the viewport, newest first.
    pub fn viewport_matches(&self) -> Result<Vec<GhosttySelection>> {
        let mut buffer = GhosttySelectionBuffer {
            ptr: std::ptr::null_mut(),
            cap: 0,
            len: 0,
        };
        let code = unsafe {
            // SAFETY: a null buffer with capacity 0 queries the size.
            ghostty_search_get(
                self.handle,
                GhosttySearchData::ViewportMatches,
                (&mut buffer as *mut GhosttySelectionBuffer).cast(),
            )
        };
        if code == GHOSTTY_SUCCESS {
            return Ok(Vec::new());
        }
        if code != GHOSTTY_OUT_OF_SPACE {
            return Err(Error {
                code,
                context: "ghostty_search_get(ViewportMatches)",
            });
        }
        let needed = buffer.len;
        if needed == 0 {
            return Ok(Vec::new());
        }
        let mut matches = vec![
            GhosttySelection {
                start: GhosttyGridRef {
                    node: std::ptr::null_mut(),
                    x: 0,
                    y: 0,
                },
                end: GhosttyGridRef {
                    node: std::ptr::null_mut(),
                    x: 0,
                    y: 0,
                },
                rectangle: false,
            };
            needed
        ];
        let mut buffer = GhosttySelectionBuffer {
            ptr: matches.as_mut_ptr(),
            cap: matches.len(),
            len: 0,
        };
        check(
            // SAFETY: `buffer` points at `matches`, which has room for `cap`.
            unsafe {
                ghostty_search_get(
                    self.handle,
                    GhosttySearchData::ViewportMatches,
                    (&mut buffer as *mut GhosttySelectionBuffer).cast(),
                )
            },
            "ghostty_search_get(ViewportMatches)",
        )?;
        matches.truncate(buffer.len.min(matches.len()));
        Ok(matches)
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_search_free(self.handle) }
    }
}
