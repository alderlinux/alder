use alder_config::{Config, ConfigStore, Kind, Origin, Schema, Source, Value, render};
use alder_config_gio::Store;

use crate::{Outcome, schemas};

/// The text of `schema`'s effective configuration.
pub fn render_area(schema: &Schema, config: &Config, defaults: bool, origin: bool) -> String {
    let mut out = String::new();
    let mut group: Vec<String> = Vec::new();
    let mut group_name = String::new();
    let flush = |out: &mut String, name: &str, lines: &mut Vec<String>| {
        if lines.is_empty() {
            return;
        }
        let all_commented = lines.iter().all(|l| l.starts_with('#'));
        if !name.is_empty() {
            out.push_str(&format!(
                "{}[{name}]\n",
                if all_commented { "# " } else { "" }
            ));
        }
        for l in lines.drain(..) {
            out.push_str(&l);
            out.push('\n');
        }
        out.push('\n');
    };
    for key in schema.keys {
        let value = config.value(key);
        let at_default = value == key.default_value();
        if at_default && !defaults {
            continue;
        }
        let comment = if at_default { "# " } else { "" };
        let tag = if origin {
            match config.origin(key) {
                Origin::Layer(Source::User) => "  # user",
                Origin::Layer(Source::Admin) => "  # admin",
                Origin::Layer(Source::Image) => "  # image",
                Origin::Default => "  # default",
            }
        } else {
            ""
        };
        let (prefix, name) = key.path.rsplit_once('.').unwrap_or(("", key.path));
        if let (Kind::Table(_), Value::Table(entries)) = (key.kind, &value) {
            flush(&mut out, &group_name, &mut group);
            group_name = key.path.to_owned();
            for (k, v) in entries {
                group.push(format!(
                    "{comment}{} = {}{tag}",
                    render(&Value::text(k)),
                    render(v)
                ));
            }
            if entries.is_empty() {
                group.push(format!("# (no {} set){tag}", key.path));
            }
            flush(&mut out, &group_name, &mut group);
            group_name.clear();
            continue;
        }
        if prefix != group_name {
            flush(&mut out, &group_name, &mut group);
            group_name = prefix.to_owned();
        }
        group.push(format!("{comment}{name} = {}{tag}", render(&value)));
    }
    flush(&mut out, &group_name, &mut group);
    out
}

pub fn run(args: &[String], store: &Store) -> Outcome {
    let (mut defaults, mut origin, mut area) = (false, false, None);
    for a in args {
        match a.as_str() {
            "--defaults" => defaults = true,
            "--origin" => origin = true,
            flag if flag.starts_with("--") => {
                return Outcome::usage(&format!("unknown option `{flag}`"));
            }
            name if area.is_none() => area = Some(name),
            _ => return Outcome::usage("show takes one area at most"),
        }
    }
    let list = schemas(area);
    let several = list.len() > 1;
    let mut out = String::new();
    for schema in &list {
        let (config, _) = store.get(schema);
        let body = render_area(schema, &config, defaults, origin);
        if several {
            out.push_str(&format!("# {}\n", schema.area.file()));
        }
        out.push_str(&body);
        if several && body.is_empty() {
            out.push('\n');
        }
    }
    Outcome::ok(out)
}
