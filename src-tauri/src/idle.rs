use std::time::{Duration, Instant};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

pub struct IdleTracker {
    last_pad_activity: Instant,
    packets: [Option<u32>; 4],
}

impl IdleTracker {
    pub fn new() -> Self {
        let long_ago = Instant::now()
            .checked_sub(Duration::from_secs(24 * 3600))
            .unwrap_or_else(Instant::now);
        Self {
            last_pad_activity: long_ago,
            packets: [None; 4],
        }
    }

    fn keyboard_mouse_idle(&self) -> u64 {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        let ok = unsafe {GetLastInputInfo(&mut info)};
        if ok == 0 {
            return 0;
        }
        let now = unsafe {GetTickCount()};
        (now.wrapping_sub(info.dwTime)/1000) as u64
    }

    fn poll_controllers(&mut self) {
        for i in 0..4u32 {
            let mut state: XINPUT_STATE = unsafe {std::mem::zeroed()};
            let result = unsafe {XInputGetState(i, &mut state)};
            let slot = &mut self.packets[i as usize];
            if result == 0 {
                if *slot != Some(state.dwPacketNumber) {
                    if slot.is_some() {
                        self.last_pad_activity = Instant::now();
                    }
                    *slot = Some(state.dwPacketNumber);
                }
            } else {
                *slot = None;
            }
        }
    }

    pub fn idle_secs(&mut self) -> u64 {
        self.poll_controllers();
        let keyboard_mouse = self.keyboard_mouse_idle();
        let pad = self.last_pad_activity.elapsed().as_secs();
        keyboard_mouse.min(pad)
    }
}