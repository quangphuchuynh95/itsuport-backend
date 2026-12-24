//! What a file really is, decided from its bytes and never from its name.

const IMAGES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const MAX_FILE_NAME: usize = 200;

/// The type of an allowed file: a screenshot or a UTF-8 text log.
pub fn detect(content: &[u8]) -> Option<&'static str> {
    if let Some(kind) = infer::get(content) {
        return IMAGES.into_iter().find(|&image| image == kind.mime_type());
    }
    let text = std::str::from_utf8(content).ok()?;
    (!text.is_empty() && !text.contains('\0')).then_some("text/plain")
}

/// The client's file name without folders and control characters, for display and downloads only.
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base.chars().filter(|c| !c.is_control()).take(MAX_FILE_NAME).collect();
    match clean.trim() {
        "" => "file".to_owned(),
        name => name.to_owned(),
    }
}
