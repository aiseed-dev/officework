#!/usr/bin/env python3
"""Makes docx files with tracked changes (ECMA-376 17.13.5) of every kind, for
`tools/docx_save_check.py`. The corpus has hardly any files with changes, so
the changes are put into real documents:

  * sample/報告書.docx           the body gets paragraphs with every run-level kind,
                                 a move, changes of properties and of the paragraph
                                 mark, numbering changes, a table with every
                                 table-level kind, and a change of the final section
  * a Microsoft template (BASE)  the same table, and changes inside the header and
                                 the first footnote

Only the output is written; the base documents are read. Usage:

  python3 tools/docx_revision_samples.py OUT_DIR [BASE_TEMPLATE.docx]
"""
import os
import re
import sys
import zipfile

D = 'w:author="Aki" w:date="2026-10-30T09:00:00Z"'
E = 'w:author="Bo" w:date="2026-10-31T01:02:03Z"'

PARAGRAPHS = f"""
<w:p><w:r><w:t>Before </w:t></w:r><w:ins w:id="9001" {D}><w:r><w:rPr><w:b/></w:rPr><w:t>inserted</w:t></w:r><w:r><w:t> text</w:t></w:r></w:ins><w:del w:id="9002" {E}><w:r><w:rPr><w:i/></w:rPr><w:delText>deleted</w:delText></w:r><w:r><w:tab/><w:delText>more</w:delText></w:r></w:del><w:r><w:t> after.</w:t></w:r></w:p>
<w:p><w:ins w:id="9003" {D}><w:del w:id="9004" {E}><w:r><w:delText>inserted and deleted</w:delText></w:r></w:del><w:r><w:t>inserted and kept</w:t></w:r></w:ins></w:p>
<w:p><w:moveFromRangeStart w:id="9005" w:name="move9" {D}/><w:moveFrom w:id="9006" {D}><w:r><w:t>moved sentence</w:t></w:r></w:moveFrom><w:moveFromRangeEnd w:id="9005"/><w:r><w:t>stays</w:t></w:r></w:p>
<w:p><w:moveToRangeStart w:id="9007" w:name="move9" {D}/><w:moveTo w:id="9008" {D}><w:r><w:t>moved sentence</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id="9007"/></w:p>
<w:p><w:pPr><w:jc w:val="center"/><w:rPr><w:ins w:id="9009" {D}/></w:rPr><w:pPrChange w:id="9010" {E}><w:pPr><w:jc w:val="left"/><w:spacing w:before="120"/></w:pPr></w:pPrChange></w:pPr><w:r><w:rPr><w:b/><w:rPrChange w:id="9011" {D}><w:rPr><w:i/></w:rPr></w:rPrChange></w:rPr><w:t>reformatted</w:t></w:r></w:p>
<w:p><w:pPr><w:rPr><w:del w:id="9012" {D}/></w:rPr></w:pPr><w:del w:id="9013" {D}><w:r><w:delText>a paragraph that is gone</w:delText></w:r></w:del></w:p>
<w:p><w:customXmlInsRangeStart w:id="9014" {D}/><w:r><w:t>custom xml</w:t></w:r><w:customXmlInsRangeEnd w:id="9014"/></w:p>
"""

TABLE = f"""
<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:left w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:right w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders><w:tblPrChange w:id="9101" {D}><w:tblPr><w:tblW w:w="5000" w:type="dxa"/></w:tblPr></w:tblPrChange></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/><w:tblGridChange w:id="9102"><w:tblGrid><w:gridCol w:w="6000"/></w:tblGrid></w:tblGridChange></w:tblGrid>
<w:tr><w:trPr><w:ins w:id="9103" {D}/><w:trPrChange w:id="9104" {D}><w:trPr><w:cantSplit/></w:trPr></w:trPrChange></w:trPr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:cellIns w:id="9105" {D}/><w:tcPrChange w:id="9106" {D}><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr></w:tcPrChange></w:tcPr><w:p><w:ins w:id="9107" {D}><w:r><w:t>new cell</w:t></w:r></w:ins></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:cellMerge w:id="9108" {D} w:vMerge="rest"/></w:tcPr><w:p><w:r><w:t>merged</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:trPr><w:del w:id="9109" {D}/></w:trPr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:cellDel w:id="9110" {D}/></w:tcPr><w:p><w:del w:id="9111" {D}><w:r><w:delText>deleted cell</w:delText></w:r></w:del></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>kept cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/><w:numberingChange w:id="9112" {D} w:original="%1."/><w:ins w:id="9113" {D}/></w:numPr></w:pPr><w:r><w:t>numbered</w:t></w:r></w:p>
"""

SECT_CHANGE = f'<w:sectPrChange w:id="9201" {D}><w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:sectPrChange>'


def inject_body(xml, blocks, sect_change=True):
    """Put `blocks` before the final w:sectPr of the body and a sectPrChange at the end of it"""
    i = xml.rfind("<w:sectPr")
    j = xml.rfind("</w:sectPr>")
    assert i > 0 and j > i
    xml = xml[:i] + blocks + xml[i:]
    if sect_change:
        j = xml.rfind("</w:sectPr>")
        xml = xml[:j] + SECT_CHANGE + xml[j:]
    return xml


def rewrite(src, dst, edit):
    with zipfile.ZipFile(src) as zin, zipfile.ZipFile(dst, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            new = edit(item.filename, data.decode("utf-8")) if item.filename.endswith(".xml") else None
            zout.writestr(item, new.encode("utf-8") if new is not None else data)


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    here = os.path.dirname(os.path.abspath(__file__))
    # 1. the sample report
    sample = os.path.join(here, "..", "sample", "報告書.docx")
    rewrite(sample, os.path.join(out, "rev-report.docx"),
            lambda n, x: inject_body(x, PARAGRAPHS + TABLE) if n == "word/document.xml" else None)
    # 2. a template: the table and changes in the header and the first footnote
    if len(sys.argv) > 2:
        base = sys.argv[2]

        def edit(n, x):
            if n == "word/document.xml":
                return inject_body(x, TABLE, sect_change=False)
            if re.fullmatch(r"word/header\d+\.xml", n) and "<w:p" in x:
                k = x.rfind("</w:hdr>")
                return x[:k] + f'<w:p><w:ins w:id="9301" {D}><w:r><w:t>header change</w:t></w:r></w:ins><w:del w:id="9302" {E}><w:r><w:delText>old header</w:delText></w:r></w:del></w:p>' + x[k:]
            if n == "word/footnotes.xml":
                m = re.search(r'<w:footnote [^>]*w:id="[1-9]\d*"[^>]*>.*?</w:p>', x, re.S)
                if m:
                    k = m.end() - len("</w:p>")
                    return x[:k] + f'<w:ins w:id="9401" {D}><w:r><w:t>note change</w:t></w:r></w:ins><w:del w:id="9402" {E}><w:r><w:delText>old note</w:delText></w:r></w:del>' + x[k:]
            return None

        rewrite(base, os.path.join(out, "rev-template.docx"), edit)


if __name__ == "__main__":
    main()
