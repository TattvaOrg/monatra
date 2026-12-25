pub mod niri;

use crate::model::Output;

pub trait DisplayBackend {
    fn name(&self) -> &'static str;
    fn list_outputs(&self) -> Result<Vec<Output>, String>;
    fn apply_outputs(&self, outputs: &[Output], dry_run: bool) -> Result<Vec<String>, String>;
}
