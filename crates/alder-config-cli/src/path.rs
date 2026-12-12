use alder_config::{ConfigStore, Source, SourceInfo};
use alder_config_gio::Store;

use crate::{Outcome, schemas};

pub fn run(args: &[String], store: &Store) -> Outcome {
    let area = match args {
        [] => None,
        [a] if !a.starts_with("--") => Some(a.as_str()),
        _ => return Outcome::usage("path takes one area at most"),
    };
    let mut out = String::new();
    for schema in schemas(area) {
        let file = store.file(&schema, Source::User);
        out.push_str(&format!(
            "{}\n  path:   {}\n",
            schema.area.file(),
            file.display()
        ));
        match store.source(&schema) {
            SourceInfo::Absent => {
                out.push_str("  state:  absent (the defaults apply)\n  Settings can write it: yes, by creating it\n");
            }
            SourceInfo::File(_) => {
                out.push_str("  state:  a file\n  Settings can write it: yes\n");
            }
            SourceInfo::Link {
                target, writable, ..
            } => {
                out.push_str(&format!("  state:  a link\n  leads to: {target}\n"));
                out.push_str(&format!(
                    "  Settings can write it: {}\n",
                    if writable {
                        "yes, the file it leads to"
                    } else {
                        "no, that file cannot be written"
                    }
                ));
            }
            SourceInfo::Managed { target, .. } => {
                out.push_str(&format!(
                    "  state:  a link\n  leads to: {target}\n  Settings can write it: no, this file is managed by a dotfiles tool\n"
                ));
            }
        }
    }
    Outcome::ok(out)
}
