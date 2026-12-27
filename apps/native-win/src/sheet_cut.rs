//! Cut cells between two BlueSheet windows: the window that pastes asks the one that cut them,
//! with `WM_COPYDATA`. The name of the cells has that window's handle.
#![allow(unsafe_code)]
use bo_ui::{CutLink, CutPlace};
use std::hash::{BuildHasher, Hasher};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA};

/// `dwData` of the two questions; other programs' messages have another number.
pub const HELD: usize = 0x424F_4331;
pub const TAKEN: usize = 0x424F_4332;

/// Longest wait for an answer in milliseconds: is it there; have the cells left.
const WAIT_HELD: u32 = 1_500;
const WAIT_TAKEN: u32 = 30_000;

/// The name of the cells and where they are, from the text of [`TAKEN`].
pub fn taken(text: &str) -> Option<(String, CutPlace)> {
    serde_json::from_str(text).ok()
}

/// The other windows as seen from window `.0`.
pub struct Windows(pub isize);

fn window_of(name: &str) -> Option<isize> {
    let hwnd = name.strip_prefix("win-")?.split_once('-')?.0;
    isize::from_str_radix(hwnd, 16).ok().filter(|h| *h != 0)
}

/// Whether the window that cut `name` answers yes.
fn ask(name: &str, question: usize, data: &str, wait: u32) -> bool {
    let (Some(hwnd), Ok(len)) = (window_of(name), u32::try_from(data.len())) else {
        return false;
    };
    let message = COPYDATASTRUCT {
        dwData: question,
        cbData: len,
        lpData: data.as_ptr().cast_mut().cast(),
    };
    let mut answer = 0;
    // SAFETY: `message` and `data` outlive the call, which waits for the answer; a handle that
    // is no window (any more) makes the call fail.
    unsafe {
        SendMessageTimeoutW(
            HWND(hwnd as _),
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const message as isize),
            SMTO_ABORTIFHUNG,
            wait,
            Some(&raw mut answer),
        );
    }
    answer == 1
}

impl CutLink for Windows {
    fn name(&self) -> String {
        // Keyed at random for every state.
        let n = std::hash::RandomState::new().build_hasher().finish();
        format!("win-{:x}-{n:016x}", self.0)
    }

    fn held(&self, name: &str) -> bool {
        ask(name, HELD, name, WAIT_HELD)
    }

    fn taken(&self, name: &str, place: &CutPlace) -> bool {
        serde_json::to_string(&(name, place)).is_ok_and(|m| ask(name, TAKEN, &m, WAIT_TAKEN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_its_window() {
        let (a, b) = (Windows(0x1234).name(), Windows(0x1234).name());
        assert_eq!(window_of(&a), Some(0x1234));
        assert_ne!(a, b);
        for bad in ["", "win-", "win-0-1", "win-zz-1", "1234-1", "win-1234"] {
            assert_eq!(window_of(bad), None, "{bad}");
        }
        let place = CutPlace {
            book: "b.xlsx".into(),
            to: "Trang tính".into(),
            row: 1,
            col: 2,
        };
        let text = serde_json::to_string(&(&a, &place)).expect("text");
        assert_eq!(taken(&text), Some((a, place)));
        assert_eq!(taken("[1]"), None);
        // No such window: no answer.
        assert!(!Windows(1).held("win-1-1"));
    }
}
