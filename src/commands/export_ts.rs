//! `app export-ts`: writes the wire types to `typescript/index.ts` (rules/B01 §7).

use std::path::Path;

use anyhow::Context;
use itsuport_core::typescript::TsExport;

/// # Errors
/// Two types share a TypeScript name, or the file cannot be written.
pub fn export_ts(output: &Path) -> anyhow::Result<()> {
    let mut export = TsExport::new();
    crate::modules::ts_types(&mut export);
    let text = export.render().map_err(anyhow::Error::msg)?;
    std::fs::create_dir_all(output).with_context(|| format!("cannot create {}", output.display()))?;
    let path = output.join("index.ts");
    std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}
