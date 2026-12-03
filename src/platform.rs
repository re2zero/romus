//! Platform helpers that GPUI does not expose directly.

use gpui_kit::{Bounds, Pixels};

/// Asks the window manager to honor a freshly opened window's requested
/// origin.
///
/// X11 window managers apply their own placement policy to new windows and
/// ignore the coordinates passed at creation time, so a restored position only
/// takes effect once the window is mapped. This nudges the window back to the
/// requested origin from a helper thread, retrying briefly while the manager
/// finishes its own placement.
pub fn ensure_window_origin(title: &str, bounds: Bounds<Pixels>, scale_factor: f32) {
    #[cfg(target_os = "linux")]
    x11::place(title, bounds, scale_factor);
    #[cfg(not(target_os = "linux"))]
    let _ = (title, bounds, scale_factor);
}

#[cfg(target_os = "linux")]
mod x11 {
    use std::time::{Duration, Instant};

    use gpui_kit::{Bounds, Pixels};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConfigureWindowAux, ConnectionExt, Window};
    use x11rb::rust_connection::RustConnection;

    const PLACEMENT_TIMEOUT: Duration = Duration::from_millis(1200);
    const POLL_INTERVAL: Duration = Duration::from_millis(60);

    pub fn place(title: &str, bounds: Bounds<Pixels>, scale_factor: f32) {
        let title = title.to_owned();
        let x = (bounds.origin.x.as_f32() * scale_factor).round() as i32;
        let y = (bounds.origin.y.as_f32() * scale_factor).round() as i32;
        let width = (bounds.size.width.as_f32() * scale_factor).round() as u16;
        let height = (bounds.size.height.as_f32() * scale_factor).round() as u16;
        let _ = std::thread::Builder::new()
            .name("romus-window-placement".into())
            .spawn(move || move_to(&title, x, y, width, height));
    }

    fn move_to(title: &str, x: i32, y: i32, width: u16, height: u16) {
        let Ok((connection, screen)) = x11rb::connect(None) else {
            return;
        };
        let root = connection.setup().roots[screen].root;
        let pid = std::process::id();
        let deadline = Instant::now() + PLACEMENT_TIMEOUT;
        let mut stable = 0;
        while Instant::now() < deadline {
            let Some(window) = find_window(&connection, root, pid, title, (width, height)) else {
                std::thread::sleep(Duration::from_millis(40));
                continue;
            };
            let Some((current_x, current_y)) = absolute_origin(&connection, window, root) else {
                std::thread::sleep(POLL_INTERVAL);
                continue;
            };
            if (current_x - x).abs() <= 1 && (current_y - y).abs() <= 1 {
                // Give the manager a moment to finish any placement animation
                // before declaring the position settled.
                stable += 1;
                if stable >= 2 {
                    return;
                }
            } else {
                stable = 0;
                log::debug!(
                    "window manager placed the window at {current_x},{current_y}; requesting {x},{y}"
                );
                if connection
                    .configure_window(window, &ConfigureWindowAux::new().x(x).y(y))
                    .is_ok()
                {
                    let _ = connection.flush();
                }
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// Finds our own toplevel window by process id, title and size. Window
    /// managers reparent client windows under decoration frames, so the tree
    /// is searched a few levels deep.
    fn find_window(
        connection: &RustConnection,
        root: Window,
        pid: u32,
        title: &str,
        size: (u16, u16),
    ) -> Option<Window> {
        let matched_atoms = MatchedAtoms::new(connection)?;
        let mut stack = vec![(root, 0u8)];
        let mut fallback = None;
        while let Some((parent, depth)) = stack.pop() {
            if depth >= 3 {
                continue;
            }
            let Ok(cookie) = connection.query_tree(parent) else {
                continue;
            };
            let Ok(tree) = cookie.reply() else {
                continue;
            };
            for child in tree.children {
                stack.push((child, depth + 1));
                if matched_atoms.pid(connection, child) != Some(pid)
                    || matched_atoms.title(connection, child).as_deref() != Some(title)
                {
                    continue;
                }
                let geometry = connection
                    .get_geometry(child)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok());
                if geometry
                    .map(|geometry| (geometry.width, geometry.height) == size)
                    .unwrap_or(false)
                {
                    return Some(child);
                }
                fallback.get_or_insert(child);
            }
        }
        fallback
    }

    struct MatchedAtoms {
        pid: u32,
        net_wm_name: u32,
        utf8_string: u32,
        wm_name: u32,
        string: u32,
    }

    impl MatchedAtoms {
        fn new(connection: &RustConnection) -> Option<Self> {
            let intern = |name: &[u8]| {
                connection
                    .intern_atom(false, name)
                    .ok()?
                    .reply()
                    .ok()
                    .map(|reply| reply.atom)
            };
            Some(Self {
                pid: intern(b"_NET_WM_PID")?,
                net_wm_name: intern(b"_NET_WM_NAME")?,
                utf8_string: intern(b"UTF8_STRING")?,
                wm_name: intern(b"WM_NAME")?,
                string: intern(b"STRING")?,
            })
        }

        fn pid(&self, connection: &RustConnection, window: Window) -> Option<u32> {
            let reply = connection
                .get_property(false, window, self.pid, AtomEnum::CARDINAL, 0, 1)
                .ok()?
                .reply()
                .ok()?;
            reply.value32()?.next()
        }

        fn title(&self, connection: &RustConnection, window: Window) -> Option<String> {
            for (property, kind) in [
                (self.net_wm_name, self.utf8_string),
                (self.wm_name, self.string),
            ] {
                let reply = connection
                    .get_property(false, window, property, kind, 0, 1024)
                    .ok()?
                    .reply()
                    .ok()?;
                if !reply.value.is_empty() {
                    return Some(String::from_utf8_lossy(&reply.value).into_owned());
                }
            }
            None
        }
    }

    fn absolute_origin(
        connection: &RustConnection,
        window: Window,
        root: Window,
    ) -> Option<(i32, i32)> {
        let reply = connection
            .translate_coordinates(window, root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some((reply.dst_x as i32, reply.dst_y as i32))
    }
}
