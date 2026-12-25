#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod stub;

#[cfg(windows)]
pub use windows::run;
#[cfg(not(windows))]
pub use stub::run;
