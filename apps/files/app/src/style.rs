//! Files-specific selectors. Palette names follow the kit even when the scheme changes.
use alder_tokens::Tokens;
use libadwaita::gtk;

#[derive(Clone, Copy)]
pub struct Icons {
    pub grid: i32,
    pub list: i32,
}

pub struct Style {
    pub icons: Icons,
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
        let list_icon = app("pathbar-crumb-height")?;
        let css = format!(
            r#"
        .files button.alder-row:disabled, .files button.alder-tool:disabled,
        .files button:disabled * {{ filter: none; opacity: 1; color: @alder-ink-3; }}
        .files .files-tabs {{ padding: 0 {gap}px {half}px; }}
        .files .files-tab {{ min-height: {foot}px; padding: 0 {half}px; border-radius: {control}px; }}
        .files .files-tab.current {{ background: @alder-fill-2; }}
        .files .files-tab.current .files-tab-title {{ font-weight: bold; color: @alder-ink; }}
        .files .files-tab-title {{ margin-left: {gap}px; font-weight: normal; }}
        .files .files-tab-divider {{ margin: {gap}px 0; }}
        .files .files-tab button {{ padding: 0; color: @alder-ink-2; }}
        .files .files-tab button.files-tab-focus {{ padding-left: {close}px; }}
        .files .files-tab button.alder-tool {{ min-width: {close}px; min-height: {close}px; border-radius: {pill}px; }}
        .files .files-tab:not(.current):not(:hover):not(:focus-within) button.alder-tool {{ opacity: 0; }}
        .files .files-caption, .files .files-foot {{ padding: 0 {inset}px; }}
        .files .files-caption {{ min-height: {header}px; }}
        .files .files-heading {{ font-size: {caption}px; font-weight: bold; color: @alder-ink-3; }}
        .files .files-foot {{ min-height: {foot}px; }}
        .files .files-foot > label, .files .files-sort {{ color: @alder-ink-2; font-size: {small}px; }}
        .files .files-trash-band {{ margin: {pad}px {pad}px {half}px; }}
        .files .files-foot > label.files-trash-lead {{ font-weight: bold; color: @alder-ink; }}
        .files .files-trash-dot {{ margin: 0 {pad_v}px; color: @alder-ink-3; }}
        .files .files-trash-buttons {{ margin-left: {pad_v}px; }}
        .files .files-trash-buttons button {{ margin-left: {gap}px; }}
        .files .files-trash-chip {{ margin-right: {gap}px; }}
        .files separator {{ background: @alder-hairline; }}
        .files .files-project {{ margin: {pad}px {pad}px 0; padding: {pad_v}px; border: {line}px solid @alder-hairline; border-radius: {card}px; background: @alder-paper-raised; }}
        .files .files-project-icon {{ padding: {gap}px; margin-right: {pad_v}px; color: @alder-ink-2; background: @alder-fill-1; border-radius: {chip}px; }}
        .files .files-grove-title {{ margin-bottom: {half}px; }}
        .files .files-grove-title .alder-chip, .files .files-project > .alder-btn {{ margin-right: {gap}px; }}
        .files .files-project-name {{ font-weight: bold; }}
        .files .files-branch, .files .files-badge {{ padding: {line}px {half}px; border-radius: {chip}px; font-size: {small}px; font-variant-numeric: tabular-nums; }}
        .files .files-branch {{ margin-left: {gap}px; color: @alder-ink-2; background: @alder-fill-1; }}
        .files .files-note {{ margin-left: {pad_v}px; color: @alder-ink-3; font-size: {small}px; }}
        .files .files-badge.inside {{ color: @alder-warn; }}
        .files .files-badge.modified {{ color: @alder-warn-text; background: @alder-warn-soft; }}
        .files .files-badge.added {{ color: @alder-ok-text; background: @alder-ok-soft; }}
        .files .files-badge.untracked {{ color: @alder-info; background: @alder-info-soft; }}
        .files .files-badge.problem {{ color: @alder-danger-text; background: @alder-danger-soft; }}
        .files .files-ignored, .files .files-ignored label {{ color: @alder-ink-3; }}
        .files .files-ignored image {{ filter: grayscale(1); }}
        columnview.files-list {{ margin: {pad}px; background: @alder-paper; color: @alder-ink; }}
        .files-list header, .files-list header * {{ opacity: 1; filter: none; font-size: {caption}px; color: @alder-ink-2; }}
        .files-list header button {{ min-height: {head_height}px; padding: 0 {pad_v}px; background: @alder-paper; }}
        .files-list header button:first-child {{ padding-left: {name_inset}px; }}
        .files-list header button:hover {{ background: @alder-fill-1; }}
        .files-list listview {{ background: @alder-paper; }}
        .files-list row {{ min-height: {row_height}px; background: @alder-paper-raised; color: @alder-ink; padding: 0; }}
        .files-list row:first-child {{ border-radius: {card}px {card}px 0 0; }}
        .files-list row:last-child {{ border-radius: 0 0 {card}px {card}px; }}
        .files-list row + row {{ border-top: {line}px solid @alder-hairline; }}
        .files-list cell {{ padding: 0 {pad_v}px; }}
        .files-list .files-entry-icon {{ min-width: {list_icon}px; min-height: {list_icon}px; color: @alder-ink-2; background: @alder-fill-1; border-radius: {chip}px; }}
        .files-list .files-entry-name {{ margin-left: {pad_v}px; }}
        .files-list .files-detail {{ min-width: {column}px; color: @alder-ink-2; font-size: {small}px; font-variant-numeric: tabular-nums; }}
        .files-list row:hover {{ background: @alder-fill-1; }}
        .files-list row:selected {{ background: @alder-accent-soft; }}
        .files-list row:selected .files-entry-name {{ color: @alder-accent-text; font-weight: bold; }}
        gridview.files-grid {{ background: @alder-paper; color: @alder-ink; padding: 0 {pad}px; }}
        gridview.files-grid > child {{ background: transparent; color: @alder-ink; padding: {half}px {gap}px; }}
        .files-grid .files-tile {{ padding: {pad_v}px {half}px; border-radius: {card}px; }}
        .files-grid > child:hover .files-tile {{ background: @alder-fill-1; }}
        .files-grid .files-name {{ margin-top: {gap}px; padding: {line}px {gap}px; border-radius: {chip}px; }}
        .files-grid .files-meta {{ font-size: {small}px; color: @alder-ink-3; }}
        .files-grid > child:selected .files-tile {{ background: @alder-accent-soft; }}
        .files-grid > child:selected .files-name {{ background: @alder-accent; color: @alder-accent-ink; font-weight: bold; }}
        .files-grid > child:selected .files-meta {{ color: @alder-accent-text; }}
        .files-grid .files-page {{ min-width: {page_width}px; min-height: {page_height}px; margin-bottom: {page_lift}px; border-radius: {page_radius}px; background: @alder-file-doc; box-shadow: 0 0 0 {line}px @alder-hairline-strong, 0 {page_drop}px {tag_inset}px alpha(@alder-shadow, 0.12); }}
        .files-grid .files-page > image {{ -gtk-icon-size: {glyph}px; margin-bottom: {glyph_lift}px; opacity: 0.8; }}
        .files-grid .files-page .files-tag {{ margin: {tag_inset}px; min-height: {tag_height}px; padding: 0 {tag_pad}px; border-radius: {tag_radius}px; color: @alder-file-doc; font-size: {tag_font}px; font-weight: bold; }}
        .files-grid .files-ignored .files-page {{ filter: grayscale(1); opacity: 0.55; }}
        image.files-entry-icon {{ -gtk-icon-size: {list_glyph}px; }}
        {tints}
        .files .files-star {{ background: @alder-paper-raised; color: @alder-warn; padding: {line}px; border-radius: {pill}px; }}
        "#,
            header = app("header-height")?,
            close = app("window-control")?,
            control = tokens.radius("control"),
            head_height = app("table-head-height")?,
            row_height = space("10")?,
            column = app("usage-col-width")?,
            name_inset = app("table-pad-start")? + list_icon + space("3")?,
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
            pill = tokens.radius("pill"),
            page_width = app("file-page-width")?,
            page_height = app("file-page-height")?,
            page_lift = app("file-page-lift")?,
            page_radius = app("file-page-radius")?,
            page_drop = app("row-gap")? * 2.0,
            glyph = app("file-glyph")?,
            glyph_lift = app("file-glyph-lift")?,
            list_glyph = app("file-list-glyph")?,
            tag_inset = app("file-tag-inset")?,
            tag_height = app("file-tag-height")?,
            tag_pad = app("file-tag-pad")?,
            tag_radius = app("file-tag-radius")?,
            tag_font = app("file-tag-font")?,
            tints = crate::file_art::tint_css(),
        );
        let pixels = |v: f32| v.round() as i32;
        Ok(Self {
            icons: Icons {
                grid: pixels(icon),
                list: pixels(list_icon),
            },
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
