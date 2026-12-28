"""Polar plots with a list of polars and a table of the selected one."""

from __future__ import annotations

import math

from PySide6.QtCore import Qt
from PySide6.QtGui import QColor, QIcon, QPixmap
from PySide6.QtWidgets import (
    QFileDialog,
    QHeaderView,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QSplitter,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..polar import COLUMNS
from .plots import PolarPlots, color_of
from .session import Session
from .widgets import caption, hbox

HEADERS = ("α", "CL", "CD", "CDp", "CM", "Xtr top", "Xtr bot")
IMPORT_FILTER = "Polars (*.txt *.pol *.dat *.csv);;All files (*)"
FORMATS = ("{:.3f}", "{:.4f}", "{:.5f}", "{:.5f}", "{:.4f}", "{:.4f}", "{:.4f}")


class PolarTab(QSplitter):
    def __init__(self, session: Session) -> None:
        super().__init__(Qt.Orientation.Horizontal)
        self.session = session
        self.plots = PolarPlots()
        self.addWidget(self.plots)

        side = QWidget()
        layout = QVBoxLayout(side)
        layout.setContentsMargins(8, 8, 8, 8)
        layout.addWidget(caption("POLARS  (check to show)"))
        self.list = QListWidget()
        self.list.itemChanged.connect(self._on_item_changed)
        self.list.currentRowChanged.connect(self._fill_table)
        layout.addWidget(self.list, 1)

        load = QPushButton("Import…")
        load.setToolTip("Overlay XFOIL polar files, rfoil exports or CSV data with a line of column labels")
        load.clicked.connect(self._import)
        export = QPushButton("Export…")
        export.clicked.connect(self._export)
        remove = QPushButton("Remove")
        remove.clicked.connect(self._remove)
        clear = QPushButton("Clear all")
        clear.clicked.connect(session.clear_polars)
        layout.addWidget(hbox(load, export, remove, clear))

        self.table = QTableWidget(0, len(HEADERS))
        self.table.setHorizontalHeaderLabels(HEADERS)
        self.table.verticalHeader().setVisible(False)
        self.table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
        self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
        self.table.verticalHeader().setDefaultSectionSize(22)
        layout.addWidget(self.table, 2)
        self.addWidget(side)
        self.setStretchFactor(0, 3)
        self.setStretchFactor(1, 1)
        self.setSizes([820, 480])

        self._current = None
        session.polars_changed.connect(self.refresh)
        session.solved.connect(self._on_solved)

    def refresh(self) -> None:
        """Rebuilds the list from the session, keeping the selection."""
        polars = self.session.polars
        row = self.list.currentRow()
        self.list.blockSignals(True)
        self.list.clear()
        for i, polar in enumerate(polars):
            item = QListWidgetItem(_swatch(color_of(i)), polar.label)
            item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            item.setCheckState(Qt.CheckState.Checked if polar.visible else Qt.CheckState.Unchecked)
            ncrit = "" if math.isnan(polar.ncrit) else f", Ncrit {polar.ncrit:g}"
            item.setToolTip(f"{polar.label}\n{len(polar)} points{ncrit}")
            self.list.addItem(item)
        self.list.blockSignals(False)
        if polars:
            self.list.setCurrentRow(min(max(row, 0), len(polars) - 1) if row >= 0 else len(polars) - 1)
        self._redraw()
        self._fill_table(self.list.currentRow())

    def _on_solved(self, solution) -> None:
        self._current = solution.point
        self._redraw()

    def _on_item_changed(self, item: QListWidgetItem) -> None:
        polar = self.session.polars[self.list.row(item)]
        polar.visible = item.checkState() == Qt.CheckState.Checked
        self._redraw()

    def _redraw(self) -> None:
        self.plots.set_polars(self.session.polars, self._current)

    def _fill_table(self, row: int) -> None:
        points = self.session.polars[row].points if 0 <= row < len(self.session.polars) else []
        self.table.setRowCount(len(points))
        for r, p in enumerate(points):
            for c, (attr, fmt) in enumerate(zip(COLUMNS, FORMATS)):
                value = getattr(p, attr)
                item = QTableWidgetItem("-" if math.isnan(value) else fmt.format(value))
                item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                self.table.setItem(r, c, item)

    def _import(self) -> None:
        paths, _ = QFileDialog.getOpenFileNames(self, "Import polars", "", IMPORT_FILTER)
        for path in paths:
            try:
                self.session.load_polar(path)
            except (ValueError, OSError) as exc:
                self.session.message.emit(f"Error: {path}: {exc}")

    def _export(self) -> None:
        row = self.list.currentRow()
        if row < 0:
            return
        name = self.session.polars[row].label.replace(" ", "_") + ".txt"
        path, _ = QFileDialog.getSaveFileName(
            self, "Export polar", name, "Text polar (*.txt *.pol);;CSV (*.csv)"
        )
        if path:
            self.session.save_polar(row, path)

    def _remove(self) -> None:
        row = self.list.currentRow()
        if row >= 0:
            self.session.remove_polar(row)


def _swatch(color: str) -> QIcon:
    pixmap = QPixmap(12, 12)
    pixmap.fill(QColor(color))
    return QIcon(pixmap)
