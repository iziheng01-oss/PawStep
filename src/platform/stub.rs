use crate::config::AppConfig;

pub fn run(_config: AppConfig) -> Result<(), String> {
    eprintln!(
        "cat-cursor desktop overlay is built for Windows 10/11.\n\
         Use `cat-cursor --preview preview.png` to render a visual preview sheet on Linux/macOS."
    );
    Ok(())
}
