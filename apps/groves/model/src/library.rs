//! The two Library pages: the images on this computer and what uses them.

use crate::format;
use groves_core::wire::ImageSummary;

/// One row of the Images page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRow {
    /// The name people know it by (`fedora-toolbox:45`), or a short ID when it has none.
    pub title: String,
    /// The full reference (`registry.fedoraproject.org/fedora-toolbox:45`), or empty.
    pub reference: String,
    /// Its size, in words.
    pub size: String,
    /// Names of the groves made from it, sorted.
    pub used_by: Vec<String>,
}

/// The short form of a reference: the last path segment (`fedora-toolbox:45`).
#[must_use]
pub fn short_name(reference: &str) -> &str {
    reference.rsplit('/').next().unwrap_or(reference)
}

/// Rows for the Images page (untagged images only when a grove uses them). `users` pairs an image ID with the grove made
/// from it. Used images come first, then by name.
#[must_use]
pub fn image_rows(images: &[ImageSummary], users: &[(String, String)]) -> Vec<ImageRow> {
    let mut rows: Vec<ImageRow> = images
        .iter()
        // An untagged leftover that no grove uses is not a base image anyone chose.
        .filter(|i| {
            i.names.as_ref().is_some_and(|n| !n.is_empty())
                || users.iter().any(|(id, _)| *id == i.id)
        })
        .map(|i| {
            let reference = i
                .names
                .as_ref()
                .and_then(|n| n.first())
                .cloned()
                .unwrap_or_default();
            let title = if reference.is_empty() {
                i.id.chars().take(12).collect()
            } else {
                short_name(&reference).to_owned()
            };
            let mut used_by: Vec<String> = users
                .iter()
                .filter(|(id, _)| *id == i.id)
                .map(|(_, g)| g.clone())
                .collect();
            used_by.sort();
            used_by.dedup();
            ImageRow {
                title,
                reference,
                size: i.size.map_or_else(|| "—".to_owned(), format::bytes),
                used_by,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.used_by
            .is_empty()
            .cmp(&a.used_by.is_empty())
            .reverse()
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_image_size_is_shown_as_dash_never_zero() {
        let images = [
            ImageSummary {
                id: "missing".into(),
                names: Some(vec!["example.org/a:1".into()]),
                size: None,
                ..ImageSummary::default()
            },
            ImageSummary {
                id: "zero".into(),
                names: Some(vec!["example.org/b:1".into()]),
                size: Some(0),
                ..ImageSummary::default()
            },
            ImageSummary {
                id: "positive".into(),
                names: Some(vec!["example.org/c:1".into()]),
                size: Some(1_000_000),
                ..ImageSummary::default()
            },
        ];
        let rows = image_rows(&images, &[]);
        assert_eq!(rows[0].title, "a:1");
        assert_eq!(rows[0].size, "—");
        assert_eq!(rows[1].title, "b:1");
        assert_eq!(rows[1].size, "0 B");
        assert_eq!(rows[2].title, "c:1");
        assert_eq!(rows[2].size, "1 MB");
    }
}
