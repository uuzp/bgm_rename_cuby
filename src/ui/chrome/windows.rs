//! 仅让主窗口的客户区延伸到顶端。保留原生可调整边框、窗口阴影、
//! 任务栏和 Alt+Tab，拖动、双击、贴靠交给 Windows 的非客户区处理。
use super::{DragArea, MIN_HEIGHT, MIN_WIDTH};
use fltk::{prelude::*, window::Window};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetClientRect, GetWindowRect, HTCAPTION, HTCLIENT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
            IsZoomed, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowPos, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
        },
    },
};

pub(super) fn show(window: &mut Window, area: DragArea) {
    window.show();
    let hwnd = window.raw_handle();
    let data = Box::into_raw(Box::new(area));
    // 主线程中的窗口独占这份拖动区句柄，窗口销毁时释放。
    unsafe {
        if SetWindowSubclass(hwnd, Some(window_proc), 1, data as usize) == 0 {
            drop(Box::from_raw(data));
            return;
        }
        let mut bounds = RECT::default();
        let mut client = RECT::default();
        GetWindowRect(hwnd, &mut bounds);
        GetClientRect(hwnd, &mut client);
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            flags | SWP_FRAMECHANGED | SWP_NOSIZE,
        );
        // 把省下的系统标题栏高度还给桌面，保持原定的客户区尺寸。
        let mut expanded = RECT::default();
        GetClientRect(hwnd, &mut expanded);
        let delta = expanded.bottom - client.bottom;
        if delta > 0 && IsZoomed(hwnd) == 0 {
            // FLTK 的最小尺寸仍会叠加原生标题栏；扣除实测高度而不是写死 DPI。
            let caption = (delta as f32 / window.pixels_per_unit()).round() as i32;
            window.size_range(MIN_WIDTH, MIN_HEIGHT - caption, 0, 0);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top - delta,
                flags,
            );
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // 仅处理系统传给本窗口的消息，其余继续交给 FLTK。
    unsafe {
        match msg {
            WM_NCCALCSIZE if lp != 0 => {
                // 两种 WPARAM 对应的结构都以新窗口 RECT 开头。
                let rect = lp as *mut RECT;
                let outer = *rect;
                DefSubclassProc(hwnd, msg, wp, lp);
                let inset = if IsZoomed(hwnd) != 0 {
                    (*rect).left - outer.left
                } else {
                    0
                };
                (*rect).top = outer.top + inset;
                return 0;
            }
            WM_NCHITTEST => {
                // 屏幕坐标可能是负数，例如位于主屏左侧的显示器。
                let mut p = POINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                let mut bounds = RECT::default();
                if ScreenToClient(hwnd, &mut p) != 0
                    && GetClientRect(hwnd, &mut bounds) != 0
                    && (0..bounds.right).contains(&p.x)
                    && (0..bounds.bottom).contains(&p.y)
                    && let Some(win) = Window::find_by_handle(hwnd)
                {
                    let scale = fltk::app::screen_scale(win.screen_num());
                    let (x, y) = ((p.x as f32 / scale) as i32, (p.y as f32 / scale) as i32);
                    if y < 6 && IsZoomed(hwnd) == 0 {
                        return (if x < 10 {
                            HTTOPLEFT
                        } else if x >= win.w() - 10 {
                            HTTOPRIGHT
                        } else {
                            HTTOP
                        }) as LRESULT;
                    }
                    let area = &*(data as *const DragArea);
                    return (if area.contains(x, y) {
                        HTCAPTION
                    } else {
                        HTCLIENT
                    }) as LRESULT;
                }
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(window_proc), id);
                drop(Box::from_raw(data as *mut DragArea));
            }
            _ => (),
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
