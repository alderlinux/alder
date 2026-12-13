//! Files-specific selectors. Palette names follow the kit even when the scheme changes.
use alder_tokens::Tokens;
use libadwaita::gtk;

pub struct Style {
    pub icon: i32,
    pub width: i32,
    pub height: i32,
    css: String,
}

impl Style {
    pub fn load() -> Result<Self, String> {
        let tokens = Tokens::load()?;
        let space = |name| {
            tokens
                .space(name)
                .ok_or_else(|| format!("missing space.{name}"))
        };
        let app = |name| {
            tokens
                .app(name)
                .ok_or_else(|| format!("missing app.{name}"))
        };
        let icon = space("10")? * 2.0;
        let tile = icon * 2.0;
        let inset = space("6")?;
        let sidebar = app("sidebar-width")? + 2.0 * app("sidebar-pad")?;
        let width = sidebar + 2.0 * inset + tile * f32::from(alder_files_model::controls::COLUMNS);
        let height = app("header-height")? + tile * 4.0 + app("pathbar-height")?;
        let css = format!(
            r#"
        .files button.alder-row:disabled, .files button.alder-tool:disabled,
        .files button:disabled * {{ filter: none; opacity: 1; color: @alder-ink-3; }}
        .files .files-caption, .files .files-foot {{ padding: 0 {inset}px; }}
        .files .files-caption {{ min-height: {header}px; }}
        .files .files-heading {{ font-size: {caption}px; font-weight: bold; color: @alder-ink-3; }}
        .files .files-foot {{ min-height: {foot}px; }}
        .files .files-foot label, .files .files-sort {{ color: @alder-ink-2; font-size: {small}px; }}
        .files separator {{ background: @alder-hairline; }}
        gridview.files-grid {{ background: @alder-paper; color: @alder-ink; padding: 0 {pad}px; }}
        gridview.files-grid > child {{ background: transparent; color: @alder-ink; padding: {half}px {gap}px; }}
        .files-grid .files-tile {{ padding: {pad_v}px {half}px; border-radius: {card}px; }}
        .files-grid > child:hover .files-tile {{ background: @alder-fill-1; }}
        .files-grid .files-name {{ margin-top: {gap}px; padding: {line}px {gap}px; border-radius: {chip}px; }}
        .files-grid .files-meta {{ font-size: {small}px; color: @alder-ink-3; }}
        .files-grid > child:selected .files-tile {{ background: @alder-accent-soft; }}
        .files-grid > child:selected .files-name {{ background: @alder-accent; color: @alder-accent-ink; font-weight: bold; }}
        .files-grid > child:selected .files-meta {{ color: @alder-accent-text; }}
        .files-grid .files-groves {{ color: @alder-grove-fen; }}
        .files-grid .files-repos {{ color: @alder-grove-slate; margin-top: {gap}px; }}
        .files-grid .files-star {{ background: @alder-paper-raised; color: @alder-warn; padding: {line}px; border-radius: {pill}px; }}
        "#,
            header = app("header-height")?,
            caption = tokens.type_size("caption"),
            small = tokens.type_size("small"),
            foot = app("pathbar-height")?,
            pad = space("5")?,
            pad_v = space("3")?,
            gap = space("2")?,
            half = space("1")?,
            line = app("row-gap")?,
            card = tokens.radius("card"),
            chip = tokens.radius("chip"),
            pill = tokens.radius("pill")
        );
        let pixels = |v: f32| v.round() as i32;
        Ok(Self {
            icon: pixels(icon),
            width: pixels(width),
            height: pixels(height),
            css,
        })
    }

    pub fn install(&self, display: &gtk::gdk::Display) {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&self.css);
        gtk::style_context_add_provider_for_display(
            display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
