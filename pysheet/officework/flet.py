"""The spreadsheet and the document as controls of a Flet program.

    import flet as ft
    from officework.flet import Sheet, Doc

    def main(page: ft.Page):
        sh = Sheet(src="orders.xlsx", sheet="Orders", expand=True,
                   watch="A2:F500", on_change=changed)
        page.add(sh)

    async def changed(e):
        df = await e.control.read_df("A1:F500")

The window that draws them is officework (the client side of Flet's
protocol); the Flet client from the Flutter project does not know these
controls and shows "OfficeworkSheet (not supported)". The wire names
(`_c`) are `OfficeworkSheet` and `OfficeworkDoc`.

Importing this module imports `flet`; the rest of officework does not.
The rules are in docs/sekkei/flet-client.ja.adoc, "表計算と文書の部品".

A DataFrame never goes through msgpack. `write_df` turns it into the bytes
of an Arrow IPC stream (any object with `__arrow_c_stream__`: polars,
pyarrow, pandas), sends them on the control's data channel and then calls
the method; `read_df` calls the method, which sends the bytes first and
then answers, and the bytes become a `polars.DataFrame` when polars is
installed (the Arrow-exporting `Frame` otherwise), as `Sheet.read_df` of
`officework.sheet` does.
"""

import asyncio
import os
from typing import Any, Optional

import flet as ft

from . import _sheet as _engine

__all__ = ["Sheet", "Doc"]

# How long a DataFrame call waits for the window to open the data channel
# (it opens when the control is shown)
_CHANNEL_WAIT = 10.0


def _absolute(path) -> Optional[str]:
    """`src` is opened by the window, whose working folder is not the
    program's: send an absolute path"""
    if path is None or path == "":
        return None
    return os.path.abspath(os.path.expanduser(os.fspath(path)))


def _grid(values) -> list:
    """The two-dimensional list `set` takes: a value is one cell, a list
    of values one row, a list of lists the rows"""
    if not isinstance(values, (list, tuple)):
        return [[_cell(values)]]
    if all(isinstance(v, (list, tuple)) for v in values):
        return [[_cell(c) for c in row] for row in values]
    if any(isinstance(v, (list, tuple)) for v in values):
        raise ValueError("values: rows must all be lists, or none of them")
    return [[_cell(c) for c in values]]


def _cell(v) -> Any:
    if v is None or isinstance(v, (bool, int, float, str)):
        return v
    return str(v)


class _ArrowChannel:
    """The data channel of a control, for DataFrames. The window opens it
    when the control is shown and tells the control with the event
    `data_channel_open` (`flet/data_channel.py`)."""

    def __init__(self) -> None:
        self._channel = None
        self._opened: Optional[asyncio.Event] = None
        # The payload that arrived last, and a lock so that one DataFrame
        # call is in flight at a time (the bytes belong to the call)
        self.last: Optional[bytes] = None
        self._lock: Optional[asyncio.Lock] = None

    def lock(self) -> asyncio.Lock:
        if self._lock is None:
            self._lock = asyncio.Lock()
        return self._lock

    def _event(self) -> asyncio.Event:
        if self._opened is None:
            self._opened = asyncio.Event()
        return self._opened

    def attach(self, channel) -> None:
        self._channel = channel
        channel.on_bytes(self._on_bytes)
        self._event().set()

    def _on_bytes(self, payload: bytes) -> None:
        self.last = bytes(payload)

    async def get(self):
        if self._channel is None:
            try:
                await asyncio.wait_for(self._event().wait(), _CHANNEL_WAIT)
            except asyncio.TimeoutError:
                raise RuntimeError(
                    "the data channel is not open: the control has to be shown "
                    "in a window that is officework"
                ) from None
        return self._channel


@ft.control("OfficeworkSheet")
class Sheet(ft.LayoutControl):
    """A spreadsheet: the grid of officework's calc, drawn in the window.

    Editing, moving, selecting and calculating happen in the window; Python
    is told only when a value in `watch` is confirmed (`on_change`) and,
    when a handler is set, when the selection changes (`on_select`).
    Values are fetched with `get` and `read_df`, not mirrored in properties.
    """

    src: Optional[str] = None
    """The file to open (xlsx, ods, csv). Made absolute here. Empty: an empty sheet."""

    sheet: Optional[str] = None
    """The name of the sheet to show. Default: the first sheet."""

    read_only: bool = False
    """Typing is refused."""

    watch: Optional[str] = None
    """The range `on_change` is sent for, such as "A2:F500". None: the whole sheet."""

    show_headers: bool = True
    """Row numbers and column letters."""

    show_grid: bool = True
    """Grid lines."""

    zoom: ft.Number = 1.0

    on_change: Optional[ft.ControlEventHandler["Sheet"]] = None
    """A value in `watch` was confirmed. `e.data` is the changed range as text
    ("C5", or "B2:D9" after a paste). One event per confirmed edit."""

    on_select: Optional[ft.ControlEventHandler["Sheet"]] = None
    """The selection changed. `e.data` is the selected range as text. Sent only
    when a handler is set."""

    on_data_channel_open: Optional[ft.EventHandler[ft.DataChannelOpenEvent]] = None

    def init(self):
        super().init()
        self._arrow = _ArrowChannel()
        self.on_data_channel_open = self._on_channel

    def before_update(self):
        super().before_update()
        self.src = _absolute(self.src)

    def _on_channel(self, e: ft.DataChannelOpenEvent):
        if e.channel_name == "arrow":
            self._arrow.attach(self.get_data_channel(e.channel_id))

    # -- cells ------------------------------------------------------------

    async def get(self, range: str) -> list:
        """The calculated values of `range` ("B2" or "B2:D9") as a list of rows.
        A number is a float or int, text a str, a boolean a bool, an empty cell None."""
        r = await self._invoke_method("get", {"range": range})
        return r

    async def set(self, range: str, values) -> int:
        """Writes `values` from the first cell of `range`. Text that starts with
        "=" is a formula, formatting stays, and one call is one undo step.
        A value is one cell, a list of values one row, a list of lists the rows.
        Returns the number of cells written."""
        r = await self._invoke_method("set", {"range": range, "values": _grid(values)})
        return r

    # -- DataFrames ---------------------------------------------------------

    async def read_df(self, range: Optional[str] = None, header: bool = True):
        """The range (the used range when None) as a DataFrame; with `header`
        the first row names the columns. A `polars.DataFrame` when polars is
        installed, otherwise the Arrow-exporting `Frame` (`pyarrow.table(frame)`)."""
        ch = self._arrow
        async with ch.lock():
            await ch.get()
            ch.last = None
            res = await self._invoke_method("read_df", {"range": range, "header": header})
            data = ch.last
            ch.last = None
        size = res.get("size") if isinstance(res, dict) else None
        if data is None or size != len(data):
            raise RuntimeError(
                f"read_df: the table did not arrive (expected {size} bytes, got "
                f"{None if data is None else len(data)})"
            )
        frame = _engine.frame_from_ipc(data)
        try:
            import polars as pl
        except ImportError:
            return frame
        return pl.DataFrame(frame)

    async def write_df(self, df, at: str = "A1", header: bool = True) -> tuple:
        """Writes a DataFrame (polars, pyarrow or pandas) from `at`, the column names
        first when `header`. Formatting stays. Returns (rows, columns) written,
        the header counted."""
        data = _engine.frame_to_ipc(df)
        ch = self._arrow
        async with ch.lock():
            channel = await ch.get()
            # One socket: the bytes reach the window before the call does
            channel.send(data)
            res = await self._invoke_method(
                "write_df", {"at": at, "header": header, "size": len(data)}
            )
        return (res["rows"], res["cols"])

    # -- files --------------------------------------------------------------

    async def save(self, path: Optional[str] = None) -> str:
        """Saves to `path`, or to the file that was opened. Returns the path."""
        r = await self._invoke_method(
            "save", {"path": _absolute(path) if path else None}
        )
        return r


@ft.control("OfficeworkDoc")
class Doc(ft.LayoutControl):
    """A document: the pages of officework's writer, drawn in the window."""

    src: Optional[str] = None
    """The file to open (docx, odt, adoc). Made absolute here. Empty: an empty document."""

    read_only: bool = False
    """Typing is refused."""

    pages: bool = True
    """True: sheets of paper one above the other. False: one continuous page."""

    on_change: Optional[ft.ControlEventHandler["Doc"]] = None
    """About a second after typing stopped. No data."""

    def before_update(self):
        super().before_update()
        self.src = _absolute(self.src)

    async def get_adoc(self) -> str:
        """The text of the document as AsciiDoc."""
        return await self._invoke_method("get_adoc", {})

    async def set_adoc(self, text: str) -> None:
        """Replaces the document with `text`, written in AsciiDoc. One undo step."""
        await self._invoke_method("set_adoc", {"text": text})

    async def save(self, path: Optional[str] = None) -> str:
        """Saves to `path`, or to the file that was opened. Returns the path."""
        return await self._invoke_method(
            "save", {"path": _absolute(path) if path else None}
        )
