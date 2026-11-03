#!/usr/bin/env python3
"""Makes odt files with tracked changes by letting LibreOffice record them, so
that the files are what LibreOffice itself writes (ODF 1.3 part 3, 5.5
`text:tracked-changes`). The odt crate's tests read these files; the files
under `odt/testdata/` were made by this script. Usage:

  python3 tools/odt_revision_samples.py OUT_DIR

It starts a headless soffice with its own profile folder (the user's settings
and windows are not touched), drives it through UNO (the python3-uno package of
the system), and writes:

  changes-basic.odt     two authors: an insertion, a deletion, an insertion
                        that another author deleted, a deletion inside one word
  changes-format.odt    attribute changes (bold, a paragraph style) with
                        recording on
  changes-join.odt      a deletion over a paragraph end, an inserted paragraph
  changes-whole.odt     deletions that start or end at paragraph borders
  changes-table.odt     a table row inserted and a table row deleted with
                        recording on
  changes-recording.odt recording on, no change made

The author of a change is the user name of the profile, set here per edit.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time

import uno
from com.sun.star.beans import PropertyValue
from com.sun.star.connection import NoConnectException


def pv(name, value):
    p = PropertyValue()
    p.Name = name
    p.Value = value
    return p


class Office:
    def __init__(self):
        self.profile = tempfile.mkdtemp(prefix="odt-rev-")
        self.port = 2002 + os.getpid() % 5000
        self.proc = subprocess.Popen(
            [
                "soffice",
                "--headless",
                "--norestore",
                "--nologo",
                f"-env:UserInstallation=file://{self.profile}",
                f"--accept=socket,host=127.0.0.1,port={self.port};urp;",
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        local = uno.getComponentContext()
        resolver = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local)
        for _ in range(120):
            try:
                self.ctx = resolver.resolve(f"uno:socket,host=127.0.0.1,port={self.port};urp;StarOffice.ComponentContext")
                break
            except NoConnectException:
                time.sleep(0.5)
        else:
            raise SystemExit("cannot reach soffice")
        self.smgr = self.ctx.ServiceManager
        self.desktop = self.smgr.createInstanceWithContext("com.sun.star.frame.Desktop", self.ctx)

    def set_author(self, first, last=""):
        provider = self.smgr.createInstanceWithContext("com.sun.star.configuration.ConfigurationProvider", self.ctx)
        access = provider.createInstanceWithArguments(
            "com.sun.star.configuration.ConfigurationUpdateAccess", (pv("nodepath", "/org.openoffice.UserProfile/Data"),)
        )
        access.setPropertyValue("givenname", first)
        access.setPropertyValue("sn", last)
        access.commitChanges()

    def new_doc(self):
        return self.desktop.loadComponentFromURL("private:factory/swriter", "_blank", 0, (pv("Hidden", True),))

    def save(self, doc, path, fmt="writer8"):
        doc.storeToURL(uno.systemPathToFileUrl(os.path.abspath(path)), (pv("FilterName", fmt),))
        doc.close(True)

    def close(self):
        try:
            self.desktop.terminate()
        except Exception:
            pass
        try:
            self.proc.wait(timeout=20)
        except Exception:
            self.proc.kill()
        shutil.rmtree(self.profile, ignore_errors=True)


def find(doc, text):
    """The range of the first occurrence of `text`"""
    sd = doc.createSearchDescriptor()
    sd.SearchString = text
    sd.SearchCaseSensitive = True
    r = doc.findFirst(sd)
    assert r is not None, text
    return r


def fresh(office, paragraphs):
    doc = office.new_doc()
    text = doc.Text
    cur = text.createTextCursor()
    for i, p in enumerate(paragraphs):
        text.insertString(cur, p, False)
        if i + 1 < len(paragraphs):
            text.insertControlCharacter(cur, 0, False)  # PARAGRAPH_BREAK
    return doc


def basic(office, out):
    doc = fresh(office, ["The quick brown fox jumps over the lazy dog.", "A second paragraph stays as it is."])
    doc.RecordChanges = True
    office.set_author("Aki", "Ito")
    r = find(doc, "quick ")
    r.String = ""  # Aki deletes "quick "
    r = find(doc, "lazy")
    cur = doc.Text.createTextCursorByRange(r.getStart())
    doc.Text.insertString(cur, "very ", False)  # Aki inserts "very "
    office.set_author("Bo", "Kato")
    r = find(doc, "very ")
    r.String = ""  # Bo deletes what Aki inserted: an insertion that another author deleted
    r = find(doc, "brown")
    cur = doc.Text.createTextCursorByRange(r.getEnd())
    doc.Text.insertString(cur, " and red", False)  # Bo inserts
    r = find(doc, "jumps")
    r.getStart().setString("")
    cur = doc.Text.createTextCursorByRange(r)
    cur.goRight(2, True)
    cur.String = ""  # Bo deletes "ju" inside a word
    office.save(doc, os.path.join(out, "changes-basic.odt"))


def fmt(office, out):
    doc = fresh(office, ["Make this word bold, and this paragraph centred.", "Plain paragraph."])
    doc.RecordChanges = True
    office.set_author("Aki", "Ito")
    r = find(doc, "bold")
    r.CharWeight = 150.0  # bold
    r = find(doc, "Make this word")
    r.ParaAdjust = 3  # CENTER
    office.save(doc, os.path.join(out, "changes-format.odt"))


def join(office, out):
    doc = fresh(office, ["First paragraph ends here.", "Second paragraph starts here.", "Third one."])
    doc.RecordChanges = True
    office.set_author("Aki", "Ito")
    start = find(doc, "ends here.").getStart()
    end = find(doc, "Second paragraph ").getEnd()
    cur = doc.Text.createTextCursorByRange(start)
    cur.gotoRange(end, True)
    cur.String = ""  # a deletion over a paragraph end
    office.set_author("Bo", "Kato")
    r = find(doc, "Third one.")
    cur = doc.Text.createTextCursorByRange(r.getEnd())
    doc.Text.insertControlCharacter(cur, 0, False)
    doc.Text.insertString(cur, "An inserted paragraph.", False)
    office.save(doc, os.path.join(out, "changes-join.odt"))


def whole(office, out):
    """Deletions that start or end at paragraph borders, to see where LibreOffice puts
    `text:change` and when it writes `text:merge-last-paragraph="false"`"""
    doc = fresh(office, ["Alpha one.", "Beta two.", "Gamma three.", "Delta four.", "Epsilon five.", "Zeta six."])
    doc.RecordChanges = True
    office.set_author("Aki", "Ito")
    # the whole of Beta, with its paragraph end
    start = find(doc, "Beta two.").getStart()
    end = find(doc, "Gamma three.").getStart()
    cur = doc.Text.createTextCursorByRange(start)
    cur.gotoRange(end, True)
    cur.String = ""
    # from the middle of Delta to the end of its text, not the paragraph end
    start = find(doc, "four.").getStart()
    end = find(doc, "four.").getEnd()
    cur = doc.Text.createTextCursorByRange(start)
    cur.gotoRange(end, True)
    cur.String = ""
    # the paragraph end of Epsilon alone
    cur = doc.Text.createTextCursorByRange(find(doc, "Epsilon five.").getEnd())
    cur.goRight(1, True)
    cur.String = ""
    office.save(doc, os.path.join(out, "changes-whole.odt"))


def table(office, out):
    doc = fresh(office, ["Before the table.", "After the table."])
    t = doc.createInstance("com.sun.star.text.TextTable")
    t.initialize(3, 2)
    cur = doc.Text.createTextCursorByRange(find(doc, "Before the table.").getEnd())
    doc.Text.insertTextContent(cur, t, False)
    for row in range(3):
        for col in range(2):
            t.getCellByPosition(col, row).String = f"r{row + 1}c{col + 1}"
    doc.RecordChanges = True
    office.set_author("Aki", "Ito")
    t.Rows.insertByIndex(3, 1)  # a row inserted at the end
    t.getCellByPosition(0, 3).String = "new"
    t.Rows.removeByIndex(1, 1)  # a row deleted
    office.save(doc, os.path.join(out, "changes-table.odt"))


def recording(office, out):
    doc = fresh(office, ["Recording is on and nothing was changed."])
    doc.RecordChanges = True
    office.save(doc, os.path.join(out, "changes-recording.odt"))


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    office = Office()
    try:
        for f in (basic, fmt, join, whole, table, recording):
            f(office, out)
            print("made", f.__name__)
    finally:
        office.close()


if __name__ == "__main__":
    main()
