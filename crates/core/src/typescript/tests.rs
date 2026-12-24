use super::*;
use crate::error::ErrorBody;

mod other {
    #[derive(ts_rs::TS)]
    #[allow(dead_code)] // only its name matters
    pub struct ErrorBody {
        id: String,
    }
}

#[test]
fn dependencies_are_declared_once() -> Result<(), String> {
    let mut export = TsExport::new();
    export.add::<ErrorBody>();
    export.add::<ErrorBody>();
    let text = export.render()?;
    for name in ["ErrorBody", "ErrorCode", "ErrorEntry"] {
        assert_eq!(text.matches(&format!("export type {name} =")).count(), 1, "{text}");
    }
    Ok(())
}

#[test]
fn two_types_cannot_share_a_name() {
    let mut export = TsExport::new();
    export.add::<ErrorBody>();
    export.add::<other::ErrorBody>();
    assert!(export.render().is_err());
}
