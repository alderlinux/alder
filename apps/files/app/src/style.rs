//! Files-specific selectors. Palette names follow the kit even when the scheme changes.
use alder_tokens::Tokens;
use libadwaita::gtk;

/// Token-derived grid geometry used both in CSS and when resolving responsive column counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridLayout {
    pub tile_min: i32,
    pub child_pad_h: i32,
    pub grid_pad_h: i32,
}

impl GridLayout {
    pub const fn column_width(self) -> i32 {
        self.tile_min + self.child_pad_h
    }
}

#[derive(Clone, Copy)]
pub struct Icons {
    pub grid: i32,
    pub list: i32,
    pub narrow: i32,
    pub layout: GridLayout,
}

pub struct Style {
    pub icons: Icons,
    pub width: i32,
    pub height: i32,
    pub min_width: i32,
    pub min_height: i32,
    pub narrow_breakpoint: alder_tokens::NarrowBreakpoint,
    css: String,
}

impl Style {
    pub fn load() -> Result<Self, String> {
        let tokens = Tokens::load()?;
        // Read the narrow-layout breakpoint token (#996) for Files' AdwBreakpoint (#830).
        let narrow_breakpoint = tokens.narrow_breakpoint()?;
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
        let tile_min = icon + space("8")?;
        let inset = space("6")?;
        let sidebar = app("sidebar-width")? + 2.0 * app("sidebar-pad")?;
        let width = sidebar + 2.0 * inset + tile * f32::from(alder_files_model::controls::COLUMNS);
        let height = app("header-height")? + tile * 4.0 + app("pathbar-height")?;
        let min_width = app("pop-width")?;
        let min_height = app("pop-width")?;
        let list_icon = app("mono")?;
        let narrow_icon = app("mono-md")?;
        let nav_height = app("pathbar-height")? + space("3")?;
        let css = format!(
            r#"
        .files button.alder-row:disabled, .files button.alder-row:disabled label:not(.alder-mono), .files button.alder-row:disabled image {{ filter: none; opacity: 1; color: @alder-ink-3; }}
        .files .files-tabbar {{ min-height: {tabbar_height}px; padding: {half}px {header_end}px 0 {gap}px; background: @alder-paper-sunken; border-bottom: {line}px solid @alder-hairline; }}
        .files .files-tabbar .alder-tabs {{ padding: 0; }}
        .files .files-tabbar .alder-tab {{ border-radius: {control}px {control}px 0 0; padding: 0 {half}px; margin-right: {half}px; }}
        .files .files-tabbar .alder-tab.current {{ background: @alder-paper; box-shadow: inset 0 {accent_line}px 0 @alder-accent, inset {line}px 0 0 @alder-hairline, inset -{line}px 0 0 @alder-hairline; }}
        .files .files-tabbar .alder-wcs {{ margin-bottom: {half}px; }}
        .files .files-nav {{ min-height: {nav_height}px; background: @alder-paper; }}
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
        .files .files-project {{ margin: 0; padding: {pad_v}px {pad}px; border: none; border-bottom: {line}px solid @alder-hairline; border-radius: 0; background: @alder-paper-raised; }}
        .files .files-project-icon {{ padding: {gap}px; margin-right: {pad_v}px; color: @alder-accent-text; background: @alder-accent-soft; border-radius: {control}px; }}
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
        columnview.files-list {{ margin: 0; background: @alder-paper; color: @alder-ink; }}
        .files-list header {{ padding: 0 {row_inset}px; border-bottom: {line}px solid @alder-hairline; background: @alder-paper; }}
        .files-list header, .files-list header * {{ opacity: 1; filter: none; font-size: {caption}px; font-weight: 600; color: @alder-ink-3; }}
        .files-list header button {{ min-height: {head_height}px; padding: 0 {row_inset}px; background: @alder-paper; }}
        .files-list header button:hover {{ background: @alder-fill-1; }}
        .files-list listview {{ background: @alder-paper; padding: {half}px {row_inset}px; }}
        .files-list row {{ min-height: {row_height}px; background: transparent; color: @alder-ink; padding: 0; border-radius: {control}px; margin: {line}px 0; }}
        .files-list cell {{ padding: 0 {row_inset}px; }}
        .files-list .files-entry-icon {{ min-width: {list_icon}px; min-height: {list_icon}px; color: @alder-ink-2; background: transparent; }}
        .files-list .files-entry-name {{ margin-left: {row_inset}px; }}
        .files-list .files-git-cell {{ min-width: {git_col}px; }}
        .files-list .files-detail {{ min-width: {column}px; color: @alder-ink-2; font-size: {small}px; font-variant-numeric: tabular-nums; }}
        .files-list row:hover {{ background: @alder-fill-1; }}
        .files-list row:selected {{ background: @alder-accent-soft; box-shadow: inset {rail}px 0 0 @alder-accent; }}
        .files-list row:selected .files-entry-name {{ color: @alder-ink; font-weight: 600; }}
        gridview.files-grid {{ background: @alder-paper; color: @alder-ink; padding: 0 {pad}px; }}
        gridview.files-grid > child {{ background: transparent; color: @alder-ink; padding: {half}px {gap}px; }}
        .files-grid .files-tile {{ min-width: {tile_min}px; padding: {pad_v}px {half}px; border-radius: {card}px; }}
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
        .files .files-narrow-head {{ min-height: {narrow_head}px; padding: 0 {gap}px; background: @alder-paper; border-bottom: {line}px solid @alder-hairline; }}
        .files .files-narrow-title, .files .files-narrow-title > button {{ font-size: {body_lg}px; font-weight: 600; color: @alder-ink; }}
        .files .files-narrow-title-chevron {{ -gtk-icon-size: {icon_sm}px; color: @alder-ink-3; margin-left: {half}px; }}
        .files .files-narrow-app-icon {{ margin-left: {half}px; margin-right: {half}px; }}
        listview.files-narrow-list {{ background: @alder-paper; color: @alder-ink; padding: {pad_v}px {pad_v}px; }}
        .files-narrow-list > row {{ min-height: {narrow_row}px; padding: {half}px {row_inset}px; border-radius: {control}px; margin: {line}px 0; background: transparent; color: @alder-ink; }}
        .files-narrow-list > row:hover {{ background: @alder-fill-1; }}
        .files-narrow-list > row:selected {{ background: @alder-accent-soft; box-shadow: inset {rail}px 0 0 @alder-accent; }}
        .files-narrow-list > row:selected .files-narrow-name {{ color: @alder-accent-text; font-weight: 600; }}
        .files-narrow-list .files-narrow-row-icon {{ min-width: {narrow_icon}px; min-height: {narrow_icon}px; }}
        .files-narrow-list .files-narrow-row-text {{ margin-left: {row_inset}px; }}
        .files-narrow-list .files-narrow-name {{ font-weight: 600; color: @alder-ink; }}
        .files-narrow-list .files-narrow-sub {{ font-size: {small}px; color: @alder-ink-2; font-variant-numeric: tabular-nums; }}
        .files-narrow-places {{ background: @alder-paper; }}
        .files-narrow-places .alder-side {{ min-width: 0; border-right: none; background: @alder-paper; padding: {gap}px {pad_v}px; }}
        .files-narrow-places .alder-row {{ min-height: {narrow_place_row}px; }}
        .files .files-narrow-foot {{ min-height: {narrow_row}px; padding: {half}px {pad_v}px {half}px {pad_h}px; background: @alder-paper; border-top: {line}px solid @alder-hairline; }}
        .files .files-narrow-foot > label {{ color: @alder-ink-2; font-size: {small}px; font-variant-numeric: tabular-nums; }}
        .files .files-narrow-details {{ background: @alder-paper; padding: {pad_h}px; }}
        .files .files-details-head {{ margin-bottom: {pad_h}px; }}
        .files .files-details-title {{ font-size: {title_size}px; font-weight: 600; color: @alder-ink; }}
        .files .files-details-sub {{ font-size: {small}px; color: @alder-ink-2; }}
        .files .files-details-card {{ background: @alder-paper-raised; border-radius: {card}px; border: {line}px solid @alder-hairline; padding: {half}px {pad_v}px; margin-bottom: {pad_h}px; }}
        .files .files-details-row {{ min-height: {details_row}px; padding: {half}px 0; }}
        .files .files-details-key {{ color: @alder-ink-2; font-size: {small}px; }}
        .files .files-details-val {{ color: @alder-ink; font-size: {small}px; font-weight: 500; }}
        .files .files-details-actions {{ margin-top: {gap}px; }}
        .files-narrow-menu {{ min-width: {sidebar_w}px; padding: {gap}px; }}
        .files-narrow-menu-heading {{ font-size: {caption}px; font-weight: 600; color: @alder-ink-3; padding: {gap}px {row_inset}px {half}px; }}
        .files-narrow-menu-item {{ padding: {half}px {row_inset}px; border-radius: {control}px; }}
        .files-narrow-menu-item:hover {{ background: @alder-fill-1; }}
        .files-narrow-menu-item.active {{ background: @alder-accent-soft; color: @alder-accent-text; font-weight: 600; }}
        "#,
            tabbar_height = space("10")?,
            header_end = app("header-pad-end")?,
            accent_line = app("stack-stroke")?,
            nav_height = nav_height,
            header = app("header-height")?,
            head_height = app("table-head-height")?,
            row_height = space("10")?,
            row_inset = app("row-pad")?,
            rail = app("ring-stroke")?,
            git_col = app("header-height")?,
            column = app("usage-col-width")?,
            caption = tokens.type_size("caption"),
            small = tokens.type_size("small"),
            body_lg = tokens.type_size("body-lg"),
            title_size = tokens.type_size("title"),
            foot = app("pathbar-height")?,
            narrow_head = app("dlg-head-height")?,
            narrow_row = app("header-height")?,
            narrow_icon = narrow_icon,
            narrow_place_row = app("settings-row-tight")?,
            details_row = app("row-height")?,
            sidebar_w = app("sidebar-width")?,
            icon_sm = app("icon-sm")?,
            pad = space("5")?,
            pad_h = space("4")?,
            pad_v = space("3")?,
            gap = space("2")?,
            half = space("1")?,
            line = app("row-gap")?,
            card = tokens.radius("card"),
            control = tokens.radius("control"),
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
            tile_min = tile_min,
            tints = crate::file_art::tint_css(),
        );
        let pixels = |v: f32| v.round() as i32;
        let layout = GridLayout {
            tile_min: pixels(tile_min),
            child_pad_h: pixels(space("2")? * 2.0),
            grid_pad_h: pixels(space("5")? * 2.0),
        };
        Ok(Self {
            icons: Icons {
                grid: pixels(icon),
                list: pixels(list_icon),
                narrow: pixels(narrow_icon),
                layout,
            },
            width: pixels(width),
            height: pixels(height),
            min_width: pixels(min_width),
            min_height: pixels(min_height),
            narrow_breakpoint,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_v4_craft_selectors_are_token_driven_and_drop_grey_boxes_and_gridlines()
    -> Result<(), String> {
        let style = Style::load()?;
        assert!(style.css.contains(".files .files-tabbar"));
        assert!(
            style
                .css
                .contains(".files .files-tabbar .alder-tab.current")
        );
        assert!(style.css.contains(".files .files-nav"));
        // Flat top-ruled project strip, no boxed card cage.
        assert!(style.css.contains(".files .files-project { margin: 0;"));
        assert!(style.css.contains("border-radius: 0;"));
        // No grey square behind folder/file icons in list view.
        assert!(
            style
                .css
                .contains(".files-list .files-entry-icon { min-width: 18px; min-height: 18px; color: @alder-ink-2; background: transparent; }")
        );
        // No inter-row horizontal gridlines; Strop 3px copper left selection rail.
        assert!(!style.css.contains(".files-list row + row"));
        assert!(!style.css.contains("header button:first-child"));
        assert!(
            style
                .css
                .contains(".files-list row:selected { background: @alder-accent-soft; box-shadow: inset 3px 0 0 @alder-accent; }")
        );
        // Disabled sidebar rows must not clobber WCAG-AA grove monogram ink.
        assert!(style.css.contains("label:not(.alder-mono)"));
        // Grid tiles carry a token-derived minimum width so labels never squeeze into oblivion.
        assert!(style.css.contains(".files-grid .files-tile { min-width:"));
        assert_eq!(style.icons.layout.tile_min, 112);
        assert_eq!(style.icons.layout.child_pad_h, 16);
        assert_eq!(style.icons.layout.grid_pad_h, 40);
        assert_eq!(style.icons.layout.column_width(), 128);
        // #996: 640 logical-pixel narrow-layout breakpoint exposed via typed tokens.
        let bp = Tokens::load()?.narrow_breakpoint()?;
        assert_eq!(bp.logical_px(), 640);
        assert_eq!(bp.max_width_px(), 639);
        assert!(bp.is_narrow(639));
        assert!(!bp.is_narrow(640));
        assert!(!bp.is_narrow(641));
        Ok(())
    }
}
