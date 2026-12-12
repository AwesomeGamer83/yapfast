//! A maximized window going full screen on Windows.
//!
//! winit gives a maximized window without the desktop's title bar the area
//! the taskbar leaves as its contents, and goes on doing so once the window
//! is full screen, as it stays maximized underneath: the taskbar's strip is
//! then the window's, drawn by no one. While one is full screen this answers
//! that message first, and leaves winit every other.

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongW, WM_NCCALCSIZE, WM_NCDESTROY, WS_CAPTION,
        },
    },
};

const ID: usize = 0x5946;

/// Has `window` fill the screen when it's made full screen, or leaves it to
/// winit again. From the window's own thread: before it goes full screen,
/// and after it's back.
pub fn cover(window: HWND, on: bool) {
    // SAFETY: the handle is a window of this thread's, alive while it runs
    // this; the procedure is a static function that holds no data.
    unsafe {
        if on {
            SetWindowSubclass(window, Some(answer), ID, 0);
        } else {
            RemoveWindowSubclass(window, Some(answer), ID);
        }
    }
}

unsafe extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: called by Windows with a live window and the message's own
    // values, which go on as they came.
    unsafe {
        match message {
            // All of the window is its contents. winit takes the caption's
            // style off only a window that's full screen.
            WM_NCCALCSIZE
                if wparam != 0 && GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION == 0 =>
            {
                return 0;
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(window, Some(answer), ID);
            }
            _ => {}
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetClientRect};
    use winit::{
        application::ApplicationHandler,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, EventLoop},
        platform::windows::EventLoopBuilderExtWindows as _,
        window::{Fullscreen, Window, WindowId},
    };

    /// The contents' height, full screen without and with [`super::cover`],
    /// and maximized again after; and the screen's.
    #[derive(Default)]
    struct Heights {
        bare: i32,
        covered: i32,
        work: i32,
        back: i32,
        screen: i32,
    }

    impl ApplicationHandler for Heights {
        fn resumed(&mut self, events: &ActiveEventLoop) {
            let made = Window::default_attributes()
                .with_decorations(false)
                .with_maximized(true);
            let window = events.create_window(made).unwrap();
            let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else {
                unreachable!("a Windows window");
            };
            let handle = handle.hwnd.get() as super::HWND;
            let height = || {
                let mut contents = RECT::default();
                // SAFETY: only writes the rectangle passed.
                unsafe { GetClientRect(handle, &mut contents) };
                contents.bottom
            };
            self.screen = window.current_monitor().unwrap().size().height as i32;
            self.work = height();
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
            self.bare = height();
            window.set_fullscreen(None);
            super::cover(handle, true);
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
            self.covered = height();
            window.set_fullscreen(None);
            super::cover(handle, false);
            self.back = height();
            events.exit();
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    #[test]
    #[ignore = "shows a full screen window for a moment"]
    fn a_maximized_window_full_screen_covers_the_taskbar() {
        let mut heights = Heights::default();
        let events = EventLoop::builder().with_any_thread(true).build().unwrap();
        events.run_app(&mut heights).unwrap();
        eprintln!(
            "screen {}, maximized {}, full screen {} by winit's own, {} covered",
            heights.screen, heights.work, heights.bare, heights.covered
        );
        assert_eq!(heights.covered, heights.screen);
        assert_eq!(heights.back, heights.work, "maximized as before");
    }
}
