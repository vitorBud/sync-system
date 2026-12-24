use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewWindow, WindowEvent};
use tauri_plugin_window_state::{StateFlags, WindowExt};

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Frame {
    width: f64,
    height: f64,
    x: i32,
    y: i32,
}

impl Frame {
    fn read(window: &WebviewWindow) -> tauri::Result<Self> {
        let size = window
            .inner_size()?
            .to_logical::<f64>(window.scale_factor()?);
        let position = window.outer_position()?;
        Ok(Self {
            width: size.width,
            height: size.height,
            x: position.x,
            y: position.y,
        })
    }

    fn restore(self, window: &WebviewWindow) -> tauri::Result<()> {
        let saved_monitor = window.monitor_from_point(self.x.into(), self.y.into())?;
        let current_monitor = window.current_monitor()?;
        let mut size = LogicalSize::new(self.width, self.height);
        if let Some(monitor) = saved_monitor.as_ref().or(current_monitor.as_ref()) {
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            let available = area.size.to_logical::<f64>(scale);
            size.width = size.width.min(available.width).max(760.0);
            size.height = size.height.min(available.height).max(540.0);
            if saved_monitor.is_some() {
                let physical = size.to_physical::<u32>(scale);
                let max_x = area.position.x + area.size.width.saturating_sub(physical.width) as i32;
                let max_y =
                    area.position.y + area.size.height.saturating_sub(physical.height) as i32;
                window.set_position(PhysicalPosition::new(
                    self.x.clamp(area.position.x, max_x),
                    self.y.clamp(area.position.y, max_y),
                ))?;
            }
        }
        window.set_size(size)?;
        if saved_monitor.is_none() {
            window.center()?;
        }
        Ok(())
    }
}

struct Geometry {
    path: PathBuf,
    normal: Mutex<Option<Frame>>,
    maximizing_until: Mutex<Option<Instant>>,
}

impl Geometry {
    fn record(&self, window: &WebviewWindow) -> tauri::Result<()> {
        if window.is_minimized()? || window.is_fullscreen()? {
            return Ok(());
        }
        if window.is_maximized()? {
            *self.maximizing_until.lock().unwrap() = None;
        } else if !self.is_maximizing() {
            *self.normal.lock().unwrap() = Some(Frame::read(window)?);
        }
        Ok(())
    }

    fn is_maximizing(&self) -> bool {
        self.maximizing_until
            .lock()
            .unwrap()
            .is_some_and(|until| Instant::now() < until)
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(frame) = *self.normal.lock().unwrap() else {
            return Ok(());
        };
        let Some(directory) = self.path.parent() else {
            return Ok(());
        };
        fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(file.as_file_mut(), &frame)?;
        file.as_file().sync_all()?;
        file.persist(&self.path)?;
        Ok(())
    }
}

pub fn setup(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let path = app.path().app_config_dir()?.join("window-geometry.json");
    let saved = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Frame>(&bytes).ok())
        .filter(|frame| frame.width >= 760.0 && frame.height >= 540.0);
    let restored = if let Some(frame) = saved {
        frame.restore(window)
    } else {
        // Keep the position used by releases that only persisted placement.
        window.restore_state(StateFlags::POSITION)
    };
    app.manage(Geometry {
        path,
        normal: Mutex::new(Frame::read(window).ok()),
        maximizing_until: Mutex::new(None),
    });
    let tracked = window.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
            let _ = tracked.state::<Geometry>().record(&tracked);
        }
    });
    restored
}

pub fn toggle_maximize(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_fullscreen()? {
        return window.set_fullscreen(false);
    }
    let geometry = window.try_state::<Geometry>();
    if window.is_maximized()? {
        if let Some(geometry) = geometry {
            *geometry.maximizing_until.lock().unwrap() = None;
        }
        return window.unmaximize();
    }
    let Some(geometry) = geometry else {
        return window.maximize();
    };
    if !geometry.is_maximizing() {
        geometry.record(window)?;
        // macOS animates zoom and can emit intermediate, non-maximized frames.
        *geometry.maximizing_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(1));
        if let Err(error) = window.maximize() {
            *geometry.maximizing_until.lock().unwrap() = None;
            return Err(error);
        }
    }
    Ok(())
}

pub fn save(app: &AppHandle) {
    if let Some(geometry) = app.try_state::<Geometry>() {
        if geometry.save().is_err() {
            eprintln!("Não foi possível salvar a geometria da janela.");
        }
    }
}
