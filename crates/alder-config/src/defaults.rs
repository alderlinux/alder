//! The image's default files, generated from the schemas: every key, commented out, with its
//! default and its description above it. They are the template to copy from; nothing reads them
//! as a layer that changes a value (a commented file is an empty one).

use crate::areas::keys;
use crate::edit::render;
use crate::schema::Schema;
use crate::value::Kind;

/// The text of `/usr/share/alder/defaults/<area>.toml` for `schema`.
pub fn defaults_file(schema: &Schema) -> String {
    let mut out = format!(
        "# {file}: every key and its default, commented out.\n\
         # Copy the line you want to change into ~/.config/alder/{file} and remove the leading \"# \".\n\
         # Generated from the schema by `cargo xtask config-defaults`; do not edit.\n",
        file = schema.area.file()
    );
    let mut group = String::new();
    for key in schema.keys {
        let (prefix, name) = match key.path.rsplit_once('.') {
            Some((p, n)) => (p, n),
            None => ("", key.path),
        };
        let is_table = matches!(key.kind, Kind::Table(_));
        if is_table {
            out.push_str(&format!("\n# {}\n# [{}]\n", key.description, key.path));
            group = key.path.to_owned();
            if schema.area == keys::AREA {
                for desk in keys::DESK {
                    out.push_str(&format!(
                        "\n# {}\n# {} = {}\n",
                        desk.title,
                        render(&crate::value::Value::text(desk.id)),
                        render(&crate::value::Value::text(desk.chord)),
                    ));
                }
            }
            continue;
        }
        if prefix != group {
            out.push_str(&format!("\n# [{prefix}]\n"));
            group = prefix.to_owned();
        }
        out.push_str(&format!(
            "\n# {}\n# {name} = {}\n",
            key.description,
            render(&key.default_value())
        ));
    }
    out
}
