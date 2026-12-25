pub mod niri;

use crate::model::{Output, WindowAction, WindowInfo};

pub trait DisplayBackend {
    fn name(&self) -> &'static str;
    fn list_outputs(&self) -> Result<Vec<Output>, String>;
    fn apply_outputs(&self, outputs: &[Output], dry_run: bool) -> Result<Vec<String>, String>;
    fn list_windows(&self) -> Result<Vec<WindowInfo>, String>;
    fn move_window_to_output(
        &self,
        window_id: u64,
        output_name: &str,
        dry_run: bool,
    ) -> Result<String, String>;
    fn window_action(
        &self,
        window_id: u64,
        action: WindowAction,
        dry_run: bool,
    ) -> Result<String, String>;
}
