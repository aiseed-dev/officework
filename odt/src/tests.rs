use kumihan::Block;

fn doc(body: &str, auto: &str) -> kumihan::Document {
    let content = format!(
        r##"<office:document-content xmlns:office="o" xmlns:text="t" xmlns:style="s" xmlns:fo="f" xmlns:table="tb"><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"##
    );
    let styles = r##"<office:document-styles><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:font-size="12pt" style:font-name="Serif"/></style:default-style></office:styles></office:document-styles>"##;
    super::parse(&content, styles, "").0
}

#[test]
fn paragraphs_runs_and_spaces() {
    let d = doc(
        r#"<text:p>  Hello   <text:span text:style-name="B">bold</text:span> world<text:s text:c="2"/>!  </text:p>"#,
        r#"<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>"#,
    );
    let Block::Para(p) = &d.blocks[0] else { panic!("not a paragraph") };
    let text: String = p.runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(text, "Hello bold world  !");
    assert!(p.runs.iter().any(|r| r.text == "bold" && r.fmt.bold));
    assert_eq!(p.runs[0].size_pt, Some(12.0));
}

#[test]
fn a_list_gives_its_marks_and_indents() {
    let d = {
        let content = r##"<office:document-content><office:automatic-styles><text:list-style style:name="L1"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment fo:margin-left="1cm" fo:text-indent="-0.5cm"/></style:list-level-properties></text:list-level-style-number></text:list-style></office:automatic-styles><office:body><office:text><text:list text:style-name="L1"><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list></office:text></office:body></office:document-content>"##;
        super::parse(content, "<x/>", "").0
    };
    let paras: Vec<&kumihan::Paragraph> = d.blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some(p) } else { None }).collect();
    assert_eq!(paras.len(), 2);
    assert_eq!(paras[0].list, kumihan::ListKind::Number);
    assert_eq!(paras[0].list_text.as_deref(), Some("%1."));
    assert_eq!(paras[0].list_id, paras[1].list_id);
    assert_eq!((paras[0].left_twips, paras[0].first_line_twips), (567, -283));
}

#[test]
fn a_table_gives_its_columns_spans_and_borders() {
    let d = doc(
        r#"<table:table table:style-name="T"><table:table-column table:style-name="C" table:number-columns-repeated="2"/><table:table-row><table:table-cell table:style-name="X" table:number-columns-spanned="2"><text:p>wide</text:p></table:table-cell><table:covered-table-cell/></table:table-row><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>"#,
        r##"<style:style style:name="T" style:family="table"><style:table-properties style:width="10cm"/></style:style><style:style style:name="C" style:family="table-column"><style:table-column-properties style:column-width="5cm"/></style:style><style:style style:name="X" style:family="table-cell"><style:table-cell-properties fo:border="0.5pt solid #000000" fo:background-color="#ff0000"/></style:style>"##,
    );
    let Block::Table(t) = &d.blocks[0] else { panic!("not a table") };
    assert_eq!(t.col_mm, vec![50.0, 50.0]);
    assert_eq!(t.width_mm, Some(100.0));
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.rows[0].len(), 1, "the covered cell is part of the span");
    assert_eq!(t.rows[0][0].col_span, 2);
    assert_eq!(t.rows[0][0].borders.top, Some(true));
    assert_eq!(t.rows[0][0].shade.as_deref(), Some("FF0000"));
}

#[test]
fn the_page_and_its_header_come_from_the_master_page() {
    let styles = r##"<office:document-styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="1cm" fo:margin-bottom="2cm" fo:margin-left="2.5cm" fo:margin-right="3cm"/><style:header-style><style:header-footer-properties fo:min-height="0.5cm" fo:margin-bottom="0.3cm"/></style:header-style></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>H<text:page-number/></text:p></style:header></style:master-page></office:master-styles></office:document-styles>"##;
    let content = r##"<office:document-content><office:body><office:text><text:p>x</text:p></office:text></office:body></office:document-content>"##;
    let d = super::parse(content, styles, "").0;
    let pg = d.page.expect("page");
    assert_eq!((pg.w_mm, pg.h_mm, pg.left_mm, pg.right_mm), (210.0, 297.0, 25.0, 30.0));
    assert!((pg.top_mm - 18.0).abs() < 0.01, "{}", pg.top_mm);
    assert_eq!(pg.header_mm, 10.0);
    let Block::Para(h) = &d.header.blocks[0] else { panic!("no header") };
    assert!(h.runs.iter().any(|r| r.text.contains(kumihan::PAGE_MARK)));
}

#[test]
fn a_footnote_is_a_mark_in_the_text_and_a_note_of_the_document() {
    let d = doc(
        r#"<text:p>Text<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The note.</text:p></text:note-body></text:note> more</text:p>"#,
        "",
    );
    assert_eq!(d.footnotes.len(), 1);
    assert!(!d.footnotes[0].endnote);
    assert_eq!(kumihan::paras_text(&d.footnotes[0].paragraphs), "The note.");
    let Block::Para(p) = &d.blocks[0] else { panic!("not a paragraph") };
    let mark = p.runs.iter().find_map(|r| r.fmt.footnote.clone()).expect("no mark");
    assert_eq!(mark.id, d.footnotes[0].id);
}

#[test]
fn the_first_page_has_its_own_header_and_a_paragraph_its_borders() {
    let styles = r##"<office:document-styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:background-color="#ffffe0"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>every</text:p></style:header><style:header-first><text:p>first</text:p></style:header-first></style:master-page></office:master-styles></office:document-styles>"##;
    let content = r##"<office:document-content><office:automatic-styles><style:style style:name="B" style:family="paragraph"><style:paragraph-properties fo:border-bottom="1pt solid #000000" fo:padding="2pt"/></style:style></office:automatic-styles><office:body><office:text><text:p text:style-name="B">x</text:p></office:text></office:body></office:document-content>"##;
    let d = super::parse(content, styles, "").0;
    assert!(d.title_pg);
    assert_eq!(kumihan::paras_text(&d.first_header.as_ref().expect("first").paragraphs), "first");
    assert_eq!(kumihan::paras_text(&d.header.paragraphs), "every");
    assert_eq!(d.page_color.as_deref(), Some("FFFFE0"));
    let Block::Para(p) = &d.blocks[0] else { panic!("not a paragraph") };
    assert!(p.border.bottom && !p.border.top);
    assert_eq!(p.border.w_pt, 1.0);
}

fn first_para(d: &kumihan::Document) -> &kumihan::Paragraph {
    d.blocks.iter().find_map(|b| if let Block::Para(p) = b { Some(p) } else { None }).expect("a paragraph")
}

#[test]
fn line_break_and_punctuation_wrap_are_read() {
    let auto = r#"<style:style style:name="S" style:family="paragraph"><style:paragraph-properties style:line-break="strict" style:punctuation-wrap="hanging"/></style:style><style:style style:name="N" style:family="paragraph"><style:paragraph-properties style:line-break="normal" style:punctuation-wrap="simple"/></style:style><style:style style:name="Q" style:family="paragraph"/>"#;
    let d = doc(r#"<text:p text:style-name="S">a</text:p><text:p text:style-name="N">b</text:p><text:p text:style-name="Q">c</text:p>"#, auto);
    let ps: Vec<&kumihan::Paragraph> = d.blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some(p) } else { None }).collect();
    assert_eq!((ps[0].flags.kinsoku, ps[0].flags.overflow_punct), (Some(true), Some(true)));
    assert_eq!((ps[1].flags.kinsoku, ps[1].flags.overflow_punct), (Some(false), Some(false)));
    // left out: LibreOffice's strict and hanging, which the layout takes when nothing is stated
    assert_eq!((ps[2].flags.kinsoku, ps[2].flags.overflow_punct), (None, None));
    assert!(ps[2].flags.kinsoku_on() && ps[2].flags.overflow_on());
}

#[test]
fn the_default_style_can_state_the_line_break() {
    let content = r##"<office:document-content xmlns:office="o" xmlns:text="t" xmlns:style="s"><office:body><office:text><text:p>x</text:p></office:text></office:body></office:document-content>"##;
    let styles = r##"<office:document-styles><office:styles><style:default-style style:family="paragraph"><style:paragraph-properties style:punctuation-wrap="simple" style:line-break="normal"/></style:default-style></office:styles></office:document-styles>"##;
    let d = super::parse(content, styles, "").0;
    let p = first_para(&d);
    assert_eq!((p.flags.kinsoku, p.flags.overflow_punct), (Some(false), Some(false)));
}

#[test]
fn odf_text_takes_libreoffices_japanese_lists() {
    let d = doc("<text:p>x</text:p>", "");
    assert_eq!(d.kinsoku_rules, kumihan::KinsokuRules::odf());
    assert!(d.kinsoku_rules.bars_start('ー') && !d.kinsoku_rules.bars_start('〜'));
}

fn settings(entries: &str) -> String {
    format!(
        r##"<office:document-settings xmlns:office="o" xmlns:config="c" xmlns:ooo="oo"><office:settings><config:config-item-set config:name="ooo:configuration-settings"><config:config-item-map-indexed config:name="ForbiddenCharacters">{entries}</config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>"##
    )
}

fn entry(lang: &str, country: &str, begin: &str, end: &str) -> String {
    format!(
        r##"<config:config-item-map-entry><config:config-item config:name="Language" config:type="string">{lang}</config:config-item><config:config-item config:name="Country" config:type="string">{country}</config:config-item><config:config-item config:name="Variant" config:type="string"/><config:config-item config:name="BeginLine" config:type="string">{begin}</config:config-item><config:config-item config:name="EndLine" config:type="string">{end}</config:config-item></config:config-item-map-entry>"##
    )
}

fn with_settings(settings: &str) -> kumihan::Document {
    let content = r##"<office:document-content xmlns:office="o" xmlns:text="t"><office:body><office:text><text:p>x</text:p></office:text></office:body></office:document-content>"##;
    super::parse_with_settings(content, "<x/>", "", settings).0
}

#[test]
fn the_documents_own_forbidden_characters_replace_the_lists() {
    // As LibreOffice writes them (read back from a document it saved)
    let d = with_settings(&settings(&entry("ja", "JP", "あ々", "い")));
    assert_eq!(d.kinsoku_rules.no_start.as_deref(), Some("あ々"));
    assert_eq!(d.kinsoku_rules.no_end.as_deref(), Some("い"));
    assert!(d.kinsoku_rules.bars_start('あ') && !d.kinsoku_rules.bars_start('ー'));
    // other lists of the odf setting stay
    assert_eq!(d.kinsoku_rules.hanging.as_deref(), Some("、。，．"));
    assert!(d.kinsoku_rules.uax14);
    // an empty ja-JP entry means no forbidden character, as in LibreOffice
    let d = with_settings(&settings(&entry("ja", "JP", "", "")));
    assert_eq!(d.kinsoku_rules.no_start.as_deref(), Some(""));
    assert!(!d.kinsoku_rules.bars_start('ー'));
    // an entry of another language, or with no country, is not used
    for e in [entry("zh", "CN", "あ", "い"), entry("ja", "", "あ", "い")] {
        let d = with_settings(&settings(&e));
        assert_eq!(d.kinsoku_rules, kumihan::KinsokuRules::odf());
    }
    // the ja-JP entry is found among others
    let d = with_settings(&settings(&format!("{}{}", entry("zh", "CN", "x", "y"), entry("ja", "JP", "あ", "い"))));
    assert_eq!(d.kinsoku_rules.no_start.as_deref(), Some("あ"));
}
