use alder_config::{Area, Layer, Schema, Source, areas, resolve};

use super::*;

static TAKEN: Schema = Schema::new(Area::new("appearance"), &[]);
static SECOND_FILES: Schema = Schema::new(Area::new("apps/files"), &[]);

fn user(text: &str) -> [Layer<'_>; 1] {
    [Layer {
        source: Source::User,
        text,
    }]
}

#[test]
fn the_registered_list_has_no_repeated_area() {
    let all = all().unwrap();
    assert_eq!(all.len(), areas::all().len() + APPS.len());
}

#[test]
fn an_app_area_is_under_apps() {
    for s in APPS {
        assert!(s.area.name().starts_with("apps/"), "{}", s.area.name());
    }
}

#[test]
fn a_desk_name_taken_by_an_app_is_refused() {
    assert_eq!(
        merge(&areas::all(), &[&TAKEN]).err(),
        Some(DuplicateArea("appearance"))
    );
}

#[test]
fn two_apps_with_one_name_are_refused() {
    assert_eq!(
        merge(
            &areas::all(),
            &[&alder_files_model::project::FILES, &SECOND_FILES]
        )
        .err(),
        Some(DuplicateArea("apps/files"))
    );
}

#[test]
fn an_app_schema_resolves_and_an_unknown_key_is_reported() {
    let schema = alder_files_model::project::FILES;
    let (config, d) = resolve(&schema, &user("[git]\nshow = false\nsurprise = 1\n"));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(
        config.value(&alder_files_model::project::GIT_SHOW),
        alder_config::Value::Bool(false)
    );
}
