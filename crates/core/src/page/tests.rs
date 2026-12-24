use super::*;

// `Page::from_rows` hands out references.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn cursor(row: &u32) -> Cursor {
    Cursor {
        key: row.to_string(),
        id: "x".to_owned(),
    }
}

#[test]
fn an_extra_row_means_there_is_another_page() -> anyhow::Result<()> {
    let page = Page::from_rows(vec![1, 2, 3], 2, cursor);
    assert_eq!(page.items, [1, 2]);
    let next = page.next_cursor.ok_or_else(|| anyhow::anyhow!("no cursor"))?;
    assert_eq!(Cursor::decode(&next)?, cursor(&2));
    assert_eq!(Page::from_rows(vec![1, 2], 2, cursor).next_cursor, None);
    Ok(())
}

#[test]
fn bad_input_is_refused() {
    assert!(Cursor::decode("nonsense").is_err());
    assert!(limit(Some(0)).is_err());
    assert!(limit(Some(MAX_LIMIT + 1)).is_err());
    assert!(limit(None).is_ok());
}
