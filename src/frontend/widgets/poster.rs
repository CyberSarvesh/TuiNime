//! Poster rendering shared by `hero` and `carousel`.
//!
//! The `Picker` is created once at startup (it knows whether the terminal speaks Kitty,
//! Sixel, iTerm2 or only unicode halfblocks). Encoded image states are cached per
//! (url, size), so a poster is decoded and encoded once rather than on every frame.
use std::cell::RefCell;
use std::collections::HashMap;

use ratatui::layout::Rect;
use ratatui::Frame;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{Resize, StatefulImage};

use crate::backend::cache::ImageCache;

const MAX_CACHED_STATES: usize = 64;

/// Ask the terminal which image protocol it speaks. Call once, after entering the alternate
/// screen and before reading events.
pub fn detect_picker() -> Picker {
    let mut picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
    let windows_terminal = std::env::var_os("WT_SESSION").is_some();
    if needs_sixel_override(picker.protocol_type(), windows_terminal) {
        // Windows Terminal often doesn't answer the query; it draws Sixel in 10x20 cells,
        // which is also the size `halfblocks()` assumes.
        picker = Picker::halfblocks();
        picker.set_protocol_type(ProtocolType::Sixel);
    }
    picker
}

fn needs_sixel_override(detected: ProtocolType, windows_terminal: bool) -> bool {
    windows_terminal && detected == ProtocolType::Halfblocks
}

pub struct PosterRenderer {
    picker: Picker,
    states: RefCell<HashMap<(String, u16, u16), StatefulProtocol>>,
}

impl PosterRenderer {
    pub fn new(picker: Picker) -> Self {
        Self {
            picker,
            states: RefCell::new(HashMap::new()),
        }
    }

    pub fn picker(&self) -> Picker {
        self.picker.clone()
    }

    /// Whether the terminal shows real images; half-block art is too coarse to read.
    pub fn draws_images(&self) -> bool {
        self.picker.protocol_type() != ProtocolType::Halfblocks
    }

    /// Draw the poster for `url` into `area` if it is already on disk.
    /// Returns `false` (draw a placeholder instead) when it isn't downloaded yet.
    pub fn render(&self, f: &mut Frame, area: Rect, url: &str, cache: &ImageCache) -> bool {
        if area.width == 0 || area.height == 0 {
            return false;
        }
        let key = (url.to_string(), area.width, area.height);
        let mut states = self.states.borrow_mut();
        if !states.contains_key(&key) {
            let Some(img) = cache.try_load_cached_image(url) else {
                return false;
            };
            if states.len() >= MAX_CACHED_STATES {
                states.clear();
            }
            states.insert(key.clone(), self.picker.new_resize_protocol(img));
        }
        if let Some(state) = states.get_mut(&key) {
            // covers are small files: enlarge them to the space they were given
            f.render_stateful_widget(
                StatefulImage::default().resize(Resize::Scale(None)),
                area,
                state,
            );
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_silent_windows_terminal_is_forced_to_sixel() {
        assert!(needs_sixel_override(ProtocolType::Halfblocks, true));
        assert!(!needs_sixel_override(ProtocolType::Halfblocks, false));
        assert!(!needs_sixel_override(ProtocolType::Kitty, true));
    }
}
