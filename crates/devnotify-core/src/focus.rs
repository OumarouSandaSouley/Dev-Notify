//! Terminal focus detection used for optional noise suppression.

/// Whether the terminal hosting the wrapped command currently has OS focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalFocus {
    /// The terminal window (or an ancestor UI host) is in the foreground.
    Focused,
    /// Another application/window currently holds OS focus.
    Unfocused,
    /// Focus could not be reliably determined (e.g., headless or unsupported session).
    Unknown,
}

/// Strategy trait for querying current terminal focus state.
pub trait FocusDetector: Send + Sync {
    /// Returns the detected [`TerminalFocus`] state.
    fn terminal_focus(&self) -> TerminalFocus;
}

/// Default OS-backed terminal focus detector.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsFocusDetector;

impl FocusDetector for OsFocusDetector {
    fn terminal_focus(&self) -> TerminalFocus {
        detect_os_focus()
    }
}

#[cfg(target_os = "windows")]
fn detect_os_focus() -> TerminalFocus {
    use std::collections::{HashMap, HashSet};
    use std::mem;

    use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    // SAFETY: Win32 window queries require no pointers except an out u32 for PID.
    let fg: HWND = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return TerminalFocus::Unknown;
    }

    let console: HWND = unsafe { GetConsoleWindow() };
    if !console.is_null() && console == fg {
        return TerminalFocus::Focused;
    }

    let mut fg_pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(fg, &mut fg_pid) };
    if fg_pid == 0 {
        return TerminalFocus::Unknown;
    }

    let self_pid = std::process::id();
    if fg_pid == self_pid {
        return TerminalFocus::Focused;
    }

    // Walk process ancestry so Windows Terminal (wt.exe) and integrated IDE terminals match.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return TerminalFocus::Unknown;
    }

    let mut parents: HashMap<u32, u32> = HashMap::new();
    let mut entry: PROCESSENTRY32W = unsafe { mem::zeroed() };
    entry.dwSize = mem::size_of::<PROCESSENTRY32W>() as u32;

    if unsafe { Process32FirstW(snap, &mut entry) } != 0 {
        loop {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            if unsafe { Process32NextW(snap, &mut entry) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snap) };

    let mut visited = HashSet::new();
    let mut current = self_pid;
    for _ in 0..64 {
        if !visited.insert(current) {
            break;
        }
        let Some(&parent) = parents.get(&current) else {
            break;
        };
        if parent == 0 || parent == current {
            break;
        }
        if parent == fg_pid {
            return TerminalFocus::Focused;
        }
        current = parent;
    }

    TerminalFocus::Unfocused
}

#[cfg(target_os = "macos")]
fn detect_os_focus() -> TerminalFocus {
    use std::collections::HashSet;
    use std::process::Command;

    let Ok(output) = Command::new("osascript")
        .args([
            "-e",
            "tell application \"System Events\" to get unix id of first application process whose frontmost is true",
        ])
        .output()
    else {
        return TerminalFocus::Unknown;
    };
    if !output.status.success() {
        return TerminalFocus::Unknown;
    }

    let Ok(front_pid) = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u32>()
    else {
        return TerminalFocus::Unknown;
    };

    let mut current = std::process::id();
    if current == front_pid {
        return TerminalFocus::Focused;
    }

    let mut visited = HashSet::new();
    for _ in 0..64 {
        if !visited.insert(current) {
            break;
        }
        let Ok(ppid_out) = Command::new("ps")
            .args(["-o", "ppid=", "-p", &current.to_string()])
            .output()
        else {
            break;
        };
        if !ppid_out.status.success() {
            break;
        }
        let Ok(parent) = String::from_utf8_lossy(&ppid_out.stdout)
            .trim()
            .parse::<u32>()
        else {
            break;
        };
        if parent == 0 || parent == current {
            break;
        }
        if parent == front_pid {
            return TerminalFocus::Focused;
        }
        current = parent;
    }

    TerminalFocus::Unfocused
}

#[cfg(all(unix, not(target_os = "macos")))]
fn detect_os_focus() -> TerminalFocus {
    use std::collections::HashSet;
    use std::fs;
    use std::process::Command;

    if std::env::var_os("DISPLAY").is_none() {
        return TerminalFocus::Unknown;
    }

    let Ok(active_out) = Command::new("xprop")
        .args(["-root", "_NET_ACTIVE_WINDOW"])
        .output()
    else {
        return TerminalFocus::Unknown;
    };
    if !active_out.status.success() {
        return TerminalFocus::Unknown;
    }

    let active_text = String::from_utf8_lossy(&active_out.stdout);
    let Some(win_id) = active_text
        .split_whitespace()
        .find(|tok| tok.starts_with("0x"))
        .map(|tok| tok.trim_end_matches(','))
    else {
        return TerminalFocus::Unknown;
    };
    if win_id == "0x0" {
        return TerminalFocus::Unknown;
    }

    let Ok(pid_out) = Command::new("xprop")
        .args(["-id", win_id, "_NET_WM_PID"])
        .output()
    else {
        return TerminalFocus::Unknown;
    };
    if !pid_out.status.success() {
        return TerminalFocus::Unknown;
    }

    let pid_text = String::from_utf8_lossy(&pid_out.stdout);
    let Some(active_pid) = pid_text
        .split('=')
        .nth(1)
        .and_then(|s| s.trim().parse::<u32>().ok())
    else {
        return TerminalFocus::Unknown;
    };

    let mut current = std::process::id();
    if current == active_pid {
        return TerminalFocus::Focused;
    }

    let mut visited = HashSet::new();
    for _ in 0..64 {
        if !visited.insert(current) {
            break;
        }
        let Ok(stat) = fs::read_to_string(format!("/proc/{current}/stat")) else {
            break;
        };
        let Some(after_comm) = stat.rfind(')').map(|idx| &stat[idx + 1..]) else {
            break;
        };
        // Field 4 in /proc/<pid>/stat (second token after ')') is ppid.
        let Some(parent) = after_comm
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u32>().ok())
        else {
            break;
        };
        if parent == 0 || parent == current {
            break;
        }
        if parent == active_pid {
            return TerminalFocus::Focused;
        }
        current = parent;
    }

    TerminalFocus::Unfocused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_focus_detector_returns_valid_variant_without_panicking() {
        let focus = OsFocusDetector.terminal_focus();
        assert!(matches!(
            focus,
            TerminalFocus::Focused | TerminalFocus::Unfocused | TerminalFocus::Unknown
        ));
    }
}
