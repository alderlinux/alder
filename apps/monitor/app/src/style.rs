//! Monitor-specific layout. Colours (including series markers) follow the kit.
use alder_tokens::Tokens;
use libadwaita::gtk;

pub struct Style {
    pub size: (i32, i32),
    css: String,
}

impl Style {
    pub fn load() -> Result<Self, String> {
        let t = Tokens::load()?;
        let app = |key| t.app(key).ok_or_else(|| format!("missing app.{key}"));
        let space = |key| t.space(key).ok_or_else(|| format!("missing space.{key}"));
        let inset = space("8")?;
        let pad = space("4")?;
        let gap = space("3")?;
        let figure = app("usage-col-width")?;
        let side = app("sidebar-width")? + 2.0 * app("sidebar-pad")?;
        let width = side + inset * 2.0 + 4.0 * (figure + pad) * 2.0 + gap * 3.0;
        let height = app("header-height")?
            + app("usage-row-height")? * 8.0
            + app("core-height")?
            + app("chart-height")?
            + inset * 3.0
            + app("table-head-height")?;
        let css = format!(
            r#"
.monitor {{ font-size: {body}px; font-variant-numeric: tabular-nums; }}
.monitor .alder-header {{ padding-left: {inset}px; }}
.monitor .alder-header .alder-title {{ font-size: {heading}px; }}
.monitor .alder-side .alder-badge {{ background: none; padding: 0; color: @alder-ink-3; font-size: {small}px; }}
.monitor .alder-side .alder-row:last-child {{ margin-top: {gap}px; }}
.monitor .machine {{ padding: {gap}px {pad}px; font-size: {small}px; background: @alder-paper-side; color: @alder-ink-2; border-top: {rule}px solid @alder-hairline; border-right: {rule}px solid @alder-hairline; }}
.monitor .machine .secondary {{ margin-top: {xs}px; color: @alder-ink-3; font-size: {caption}px; }}
.monitor .apps-tools .process-query {{ margin-right: {pad}px; min-width: {search}px; }}
.monitor .apps-tools .process-query:focus-within {{ outline: {edge}px solid @alder-accent; outline-offset: -{edge}px; }}
.monitor .result-head {{ padding: {pad}px {pad}px {sm}px 0; }}
.monitor .result-head .faint {{ margin-left: {gap}px; }}
.monitor .result-head .figure-title {{ color: @alder-ink-3; font-size: {caption}px; font-weight: 620; }}
.monitor .search-results .panel {{ margin: {rule}px; }}
.monitor .search-results .app-line + .app-line {{ border-top: {rule}px solid @alder-hairline; }}
.monitor .search-results .alder-usage {{ border-top: 0; }}
.monitor .search-results .group-button > box > image {{ margin-right: {gap}px; }}
.monitor .search-results .alder-usage.child {{ border-top: 0; background: none; padding-left: {pad}px; }}
.monitor .search-results .alder-usage.child > image {{ min-width: {toggle}px; min-height: {toggle}px; border-radius: {control}px; background: @alder-fill-2; color: @alder-ink-2; }}
.monitor .mark-hit {{ background: @alder-accent-soft; color: @alder-accent-text; }}
.monitor .apps-page {{ padding: {gap}px {inset}px 0; }}
.monitor .apps-page .alder-th {{ padding-right: {pad}px; }}
.monitor .apps-page .app-tree {{ margin: {rule}px; }}
.monitor .apps-page .group-button {{ padding: 0 0 0 {pad}px; border-radius: 0; font-weight: 400; }}
.monitor .apps-page .group-button.selected {{ background: @alder-accent-soft; }}
.monitor .app-parent > image {{ color: @alder-ink-3; }}
.monitor .apps-page .alder-usage.child {{ padding-left: {child}px; border-top: {rule}px solid @alder-hairline; }}
.monitor .app-tree .alder-usage.child > image {{ min-width: {toggle}px; min-height: {toggle}px; border-radius: {control}px; background: @alder-fill-2; color: @alder-ink-2; }}
.monitor .row-slot {{ min-width: {figure}px; padding: 0 {sm}px; }}
.monitor .row-end {{ opacity: 0; min-height: {toggle}px; padding: 0 {gap}px; font-size: {small}px; }}
.monitor .app-line:hover .row-end, .monitor .app-line:focus-within .row-end, .monitor .row-end.on {{ opacity: 1; }}
.monitor .app-line .group-button {{ padding-right: 0; }}
.monitor .processes .app-line {{ border-top: {rule}px solid @alder-hairline; background: @alder-paper-sunken; }}
.monitor .processes .app-line .alder-usage.child {{ border-top: 0; }}
.monitor .grove-actions image {{ margin-right: {sm}px; color: @alder-ink-2; }}
.monitor .grove-actions {{ padding: {sm}px {pad}px {sm}px {child}px; background: @alder-fill-2; }}
.monitor .grove-actions button {{ margin-left: {gap}px; min-height: {toggle}px; padding: 0 {gap}px; font-size: {small}px; }}
.monitor .app-summary {{ padding: {sm}px 0; margin-top: {gap}px; border-top: {rule}px solid @alder-hairline; }}
.monitor .overview {{ padding: {block}px {inset}px {inset}px; }}
.monitor .processor-chart, .monitor .transfer-chart {{ margin-top: {pad}px; padding: {pad}px; }}
.monitor .processor-chart .plot, .monitor .transfer-chart .plot {{ min-height: {plot}px; margin: {sm}px 0; }}
.monitor .processor-chart .key, .monitor .transfer-chart .key {{ margin-right: {block}px; }}
.monitor .processor-chart .key .strong, .monitor .transfer-chart .key .strong, .monitor .stat .secondary {{ margin-left: {xs}px; }}
.monitor .storage-head {{ margin: {pad}px 0 {sm}px; }}
.monitor .drive, .monitor .writer {{ padding: {gap}px {pad}px; }}
.monitor .storage-list > box + box {{ border-top: {rule}px solid @alder-hairline; }}
.monitor .drive > image, .monitor .writer > image {{ margin-right: {pad}px; }}
.monitor .drive .alder-segbar {{ margin-top: {sm}px; }}
.monitor .drive-figures {{ margin-left: {block}px; }}
.monitor .writer .alder-tag {{ margin-left: {sm}px; }}
.monitor .network-figures {{ margin-top: {pad}px; }}
.monitor .network-head {{ margin: {pad}px {pad}px {sm}px; }}
.monitor .network-head .column {{ min-width: {figure}px; }}
.monitor .drive-key {{ margin-top: {sm}px; }}
.monitor .drive-key .key {{ margin-right: {pad}px; }}
.monitor .stats {{ margin: {pad}px 0; }}
.monitor .stat {{ padding: {pad}px; }}
.monitor .stats > .stat + .stat {{ border-left: {rule}px solid @alder-hairline; border-top: 0; }}
.monitor .stat-value {{ margin-top: {xs}px; }}
.monitor .stat-value .strong {{ font-size: {title}px; font-weight: 620; }}
.monitor .stat-value .secondary {{ margin-bottom: {rule}px; }}
.monitor .stat .eyebrow, .monitor .core-title .eyebrow, .monitor .processor-chart .faint, .monitor .transfer-chart .faint, .monitor .alder-core-top {{ color: @alder-ink-2; }}
.monitor .core-title {{ margin-bottom: {gap}px; }}
.monitor .core-title .alder-chip {{ margin-right: {sm}px; }}
.monitor .alder-core-top .alder-chip {{ padding: 0; background: none; }}
.monitor .alder-core-top .alder-mono {{ margin: 0; }}
.monitor .mark {{ min-width: {tile}px; min-height: {tile}px; -gtk-icon-size: {glyph}px; border-radius: {card}px; background: @alder-ok-soft; color: @alder-ok; }}
.monitor .words {{ margin: 0 {pad}px; }}
.monitor .headline {{ font-size: {headline}px; font-weight: 650; }}
.monitor .explanation {{ margin-top: {sm}px; font-size: {large}px; color: @alder-ink-2; }}
.monitor .ranges {{ padding: {edge}px; border-radius: {control}px; background: @alder-fill-2; }}
.monitor .ranges button, .monitor .ranges button:disabled {{ padding: 0 {gap}px; min-height: {toggle}px; background: none; color: @alder-ink-2; opacity: 1; filter: none; font-weight: 500; border-radius: {chip}px; }}
.monitor .ranges button:checked {{ background: @alder-paper-raised; color: @alder-ink; box-shadow: 0 0 0 {rule}px @alder-hairline; }}
.monitor .panel {{ background: @alder-paper-raised; border-radius: {card}px; box-shadow: 0 0 0 {rule}px @alder-hairline; }}
.monitor .metrics {{ margin: {block}px 0 {block}px; }}
.monitor .metric {{ min-height: {metric}px; margin: 0 {half_gap}px; }}
.monitor .metric-summary {{ padding: {pad}px {pad}px 0; }}
.monitor .legend {{ padding: {gap}px {pad}px; }}
.monitor .legend .alder-segbar, .monitor .legend .alder-segbar .alder-seg {{ min-height: {sm}px; }}
.monitor .legend .key {{ margin-top: {sm}px; font-size: {small}px; }}
.monitor .legend .key:first-child {{ margin-right: {sm}px; }}
.monitor .legend .strong {{ margin-left: {xs}px; }}
.monitor .three-parts .alder-segbar .alder-seg:nth-child(2), .monitor .three-parts .key:nth-child(2) .alder-seg {{ opacity: {groves}; }}
.monitor .three-parts .alder-segbar .alder-seg:nth-child(3), .monitor .three-parts .key:nth-child(3) .alder-seg {{ opacity: {system}; }}
.monitor .key .alder-seg, .monitor .metric-head .alder-seg {{ min-width: {sm}px; min-height: {sm}px; margin-right: {sm}px; border-radius: {xs}px; }}
.monitor .eyebrow {{ color: @alder-ink-3; font-size: {caption}px; font-weight: 620; }}
.monitor .metric-head .eyebrow, .monitor .suffix, .monitor .open-groves {{ color: @alder-ink-2; }}
.monitor .reading {{ margin-top: {sm}px; margin-bottom: {xs}px; }}
.monitor .reading .suffix {{ margin: 0 0 {xs}px {xs}px; }}
.monitor .value {{ font-size: {display}px; font-weight: 620; }}
.monitor .secondary, .monitor .faint {{ color: @alder-ink-2; font-size: {small}px; }}
.monitor .faint {{ color: @alder-ink-3; margin-right: {xs}px; }}
.monitor .strong {{ font-weight: 580; }}
.monitor .group-title {{ min-height: {group}px; padding-bottom: {xs}px; }}
.monitor .consumers {{ margin-right: {gap}px; }}
.monitor .details {{ margin-left: {gap}px; }}
.monitor .details .panel + .devices {{ margin-top: {gap}px; }}
.monitor .details .alder-empty {{ margin: {pad}px; }}
.monitor .consumers .panel > label {{ padding: {pad}px; }}
.monitor .consumers .group-title {{ padding-right: {pad}px; }}
.monitor .figure-title {{ min-width: {figure}px; margin-left: {gap}px; }}
.monitor .panel:not(.metric) > box + box {{ border-top: {rule}px solid @alder-hairline; }}
.monitor .alder-usage {{ padding: 0 {pad}px; }}
.monitor .alder-usage > image {{ min-width: {lead}px; }}
.monitor .desktop-app > image {{ margin-left: {pad}px; min-width: {lead}px; -gtk-icon-size: {glyph}px; }}
.monitor .alder-usage .alder-mono {{ min-width: {lead}px; min-height: {lead}px; font-size: {title}px; border-radius: {control}px; }}
.monitor .alder-usage .alder-udetail, .monitor .alder-meter {{ margin-top: {xs}px; }}
.monitor .open-groves {{ padding: 0 {xs}px; min-width: {group}px; min-height: {group}px; }}
.monitor .grove {{ padding: {gap}px {pad}px; }}
.monitor .grove-name .strong {{ margin: 0 {sm}px; }}
.monitor .grove-name .faint {{ margin-left: {xs}px; margin-right: 0; }}
.monitor .grove-name .alder-mono {{ min-width: {display}px; min-height: {display}px; font-size: {large}px; }}
.monitor .limits {{ margin-top: {sm}px; }}
.monitor .limit:first-child {{ margin-right: {sm}px; }}
.monitor .limit:last-child {{ margin-left: {sm}px; }}
.monitor .laptop {{ min-height: {tile}px; padding: 0 {pad}px; }}
.monitor .laptop image {{ color: @alder-ink-3; margin-right: {gap}px; }}
.monitor .apps-banner {{ margin-bottom: {gap}px; border-radius: {card}px; overflow: hidden; }}
.monitor .mark.loading {{ background: @alder-fill-2; color: @alder-ink-3; }}
.monitor .sk {{ background: @alder-fill-2; border-radius: {xs}px; }}
.monitor .sk-dot {{ min-width: {sm}px; min-height: {sm}px; margin-right: {sm}px; }}
.monitor .sk-eyebrow {{ min-width: {sk_sm}px; min-height: {sm}px; }}
.monitor .sk-value {{ min-width: {sk_md}px; min-height: {display}px; }}
.monitor .sk-detail {{ min-width: {sk_lg}px; min-height: {sm}px; }}
.monitor .sk-chart {{ min-height: {sk_chart}px; margin-top: {pad}px; border-top: {rule}px dashed @alder-hairline-strong; }}
.monitor .sk-row {{ min-height: {sk_row}px; padding: {gap}px {pad}px; }}
.monitor .sk-avatar {{ min-width: {lead}px; min-height: {lead}px; border-radius: {control}px; margin-right: {gap}px; }}
.monitor .sk-title {{ min-height: {gap}px; }}
.monitor .sk-sub {{ min-height: {sm}px; margin-top: {sm}px; }}
.monitor .sk-title.sk-w0 {{ min-width: {sk_sm}px; }}
.monitor .sk-title.sk-w1 {{ min-width: {sk_md}px; }}
.monitor .sk-title.sk-w2 {{ min-width: {sk_lg}px; }}
.monitor .sk-title.sk-w3 {{ min-width: {sk_xl}px; }}
.monitor .sk-sub.sk-w0 {{ min-width: {sk_lg}px; }}
.monitor .sk-sub.sk-w1 {{ min-width: {sk_xl}px; }}
.monitor .sk-sub.sk-w2 {{ min-width: {sk_xxl}px; }}
.monitor .sk-sub.sk-w3 {{ min-width: {sk_xxl}px; }}
.monitor .sk-fig {{ min-width: {sk_fig}px; min-height: {gap}px; margin-left: {pad}px; }}
.monitor .memory-limit-bar {{ margin-top: {sm}px; }}
.monitor .memory-limit-note {{ margin-top: {xs}px; }}
.monitor .startup-head {{ margin: {pad}px {pad}px {sm}px 0; }}
.monitor .startup-impact-head, .monitor .startup-impact {{ min-width: {startup_imp}px; margin-right: {pad}px; }}
.monitor .startup-impact {{ font-size: {small}px; font-weight: 570; color: @alder-ink-2; }}
.monitor .startup-impact.hi {{ color: @alder-warn-text; }}
.monitor .startup-switch-slot {{ min-width: {switch_w}px; }}
.monitor .startup-list > box + box {{ border-top: {rule}px solid @alder-hairline; }}
.monitor .startup-row {{ padding: {gap}px {pad}px; }}
.monitor .startup-lead {{ min-width: {lead}px; min-height: {lead}px; -gtk-icon-size: {glyph}px; margin-right: {gap}px; }}
.monitor .startup-glyph {{ min-width: {lead}px; min-height: {lead}px; border-radius: {control}px; background: @alder-fill-2; color: @alder-ink-2; margin-right: {gap}px; }}
.monitor .startup-none {{ padding: {pad}px; }}
.monitor .startup-empty {{ margin-top: {pad}px; padding: {pad}px; }}
.monitor .info-band {{ margin-top: {pad}px; padding: {gap}px {pad}px; border-radius: {control}px; background: @alder-fill-1; box-shadow: inset 0 0 0 {rule}px @alder-hairline; }}
.monitor .info-band > image {{ color: @alder-ink-3; margin-right: {gap}px; }}
.monitor .power-mode-btn {{ margin-left: {gap}px; min-height: {toggle}px; padding: 0 {gap}px; font-size: {small}px; }}
.monitor .proc-head {{ padding-left: {pad}px; }}
.monitor .proc-pid-col, .monitor .proc-pid {{ min-width: {pid_w}px; margin-right: {gap}px; }}
.monitor .proc-own-col, .monitor .proc-own {{ min-width: {own_w}px; margin-right: {gap}px; }}
.monitor .proc-list {{ margin: {rule}px; }}
.monitor .proc-list > box + box {{ border-top: {rule}px solid @alder-hairline; }}
.monitor .proc-row {{ min-height: {proc_h}px; }}
.monitor .proc-row.selected {{ background: @alder-accent-soft; }}
.monitor .proc-select {{ padding: 0 0 0 {pad}px; border-radius: 0; font-weight: 400; }}
.monitor .proc-name {{ font-weight: 520; }}
.monitor .proc-chip-slot {{ margin-left: {sm}px; }}
.monitor .proc-ending-slot {{ margin-left: {sm}px; }}
.monitor .proc-pid {{ color: @alder-ink-3; font-size: {small}px; }}
.monitor .proc-own {{ color: @alder-ink-2; font-size: {small}px; }}
.monitor .proc-num {{ min-width: {figure}px; margin-left: {gap}px; font-size: {body}px; }}
.monitor .proc-num.hi {{ font-weight: 620; }}
.monitor .proc-num.lo {{ color: @alder-ink-3; }}
"#,
            chip = t.radius("chip"),
            switch_w = app("switch-width")? + space("3")?,
            startup_imp = figure * 0.75,
            pid_w = figure * 0.65,
            own_w = figure * 0.85,
            proc_h = app("row-height")? + space("2")?,
            sk_sm = figure * 0.75,
            sk_md = figure,
            sk_lg = figure * 1.4,
            sk_xl = figure * 1.8,
            sk_xxl = figure * 2.2,
            sk_fig = figure * 0.55,
            sk_chart = app("chart-height")? * 0.7,
            sk_row = app("usage-row-height")?,
            child = app("usage-child-inset")?,
            search = figure * 3.0,
            xs = space("1")?,
            sm = space("2")?,
            block = space("5")?,
            rule = app("row-gap")?,
            edge = app("seg-gap")?,
            caption = t.type_size("caption"),
            small = t.type_size("small"),
            body = t.type_size("body"),
            large = t.type_size("body-lg"),
            title = t.type_size("title"),
            headline = t.type_size("heading") + space("1")?,
            heading = t.type_size("heading"),
            half_gap = gap / 2.0,
            display = t.type_size("display"),
            tile = app("mono-lg")?,
            glyph = app("app-icon")?,
            card = t.radius("card"),
            control = t.radius("control"),
            toggle = app("pathbar-crumb-height")?,
            plot = app("chart-height")? * 2.0 + app("core-gap")?,
            metric = app("chart-height")? + 2.0 * inset,
            groves = 2.0 * app("chart-fill-top")?,
            system = app("chart-fill-top")?,
            group = app("window-control")?,
            lead = app("row-height")?,
        );
        Ok(Self {
            size: (width.round() as i32, height.round() as i32),
            css,
        })
    }

    pub fn install(&self) {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&self.css);
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
        #[cfg(any(debug_assertions, feature = "fixture"))]
        {
            let theme = gtk::IconTheme::for_display(&display);
            theme.add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/icons"));
            theme.add_search_path(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../design/assets/app-icons"
            ));
        }
    }
}
