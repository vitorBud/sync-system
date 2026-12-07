use super::application::Application;

pub(super) enum Sample {
    Active(Application, i64),
    Idle,
    PermissionRequired,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(super) use macos::sample;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub(super) use windows::sample;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(super) fn sample() -> Sample {
    Sample::PermissionRequired
}
