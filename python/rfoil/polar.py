"""Accumulated polars and their file formats."""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

import numpy as np

from ._core import OperatingPoint, PolarFile, Settings

#: Columns of a polar, in the order of the plain-text polar file.
COLUMNS = ("alpha", "cl", "cd", "cdp", "cm", "xtr_top", "xtr_bottom")


class PolarPoint(NamedTuple):
    """A point read from a file, in the order of ``COLUMNS``; ``nan`` if not listed there."""

    alpha: float
    cl: float
    cd: float
    cdp: float
    cm: float
    xtr_top: float
    xtr_bottom: float


class ScalingLaw(NamedTuple):
    """How one kind of polar varies Reynolds and Mach number with CL."""

    reynolds_type: int
    mach_type: int
    reynolds_law: str
    mach_law: str


#: The scaling laws by their ``Settings.scaling`` name, as numbered and worded
#: in the header of a plain-text polar file.
SCALING_LAWS = {
    "fixed": ScalingLaw(1, 1, "fixed", "fixed"),
    "lift": ScalingLaw(2, 2, "~ 1/sqrt(CL)", "~ 1/sqrt(CL)"),
    "lift_speed": ScalingLaw(3, 1, "~ 1/CL", "fixed"),
}


@dataclass
class Polar:
    """Converged operating points for one airfoil and one set of conditions.

    A polar read from a file names it in ``source``, and conditions the file
    does not state are ``nan``.
    """

    airfoil: str
    reynolds: float
    mach: float
    ncrit: float
    xtr_top: float = 1.0
    xtr_bottom: float = 1.0
    scaling: str = "fixed"
    points: list[OperatingPoint | PolarPoint] = field(default_factory=list)
    source: str = ""
    visible: bool = True

    @classmethod
    def for_settings(cls, airfoil: str, settings: Settings) -> Polar:
        return cls(
            airfoil=airfoil,
            reynolds=settings.reynolds,
            mach=settings.mach,
            ncrit=settings.ncrit,
            xtr_top=settings.xtr_top,
            xtr_bottom=settings.xtr_bottom,
            scaling=settings.scaling,
        )

    @classmethod
    def load(cls, path: str | Path) -> Polar:
        """Reads an XFOIL polar save file, an rfoil export or a CSV table."""
        path = Path(path)
        table = PolarFile.parse(path.read_text(encoding="utf-8", errors="replace"))
        return cls(
            airfoil=table.airfoil or path.stem,
            reynolds=table.reynolds,
            mach=table.mach,
            ncrit=table.ncrit,
            xtr_top=table.xtr_top,
            xtr_bottom=table.xtr_bottom,
            scaling=table.scaling,
            points=[PolarPoint(*row) for row in table.rows],
            source=path.name,
        )

    @property
    def label(self) -> str:
        label = self.airfoil
        if self.reynolds <= 0:
            label += "  inviscid"
        elif not math.isnan(self.reynolds):
            label += f"  Re {self.reynolds / 1e6:g}M"
        if self.mach > 0:
            label += f"  M {self.mach:g}"
        if self.scaling != "fixed":
            label += f"  type {SCALING_LAWS[self.scaling].reynolds_type}"
        if self.source:
            label += f"  [{self.source}]"
        return label

    def matches(self, airfoil: str, settings: Settings) -> bool:
        """True if points computed with ``settings`` belong in this polar.

        Never true for a polar read from a file, so that it stays as it was read.
        """
        return (
            not self.source
            and self.airfoil == airfoil
            and self.reynolds == settings.reynolds
            and self.mach == settings.mach
            and self.ncrit == settings.ncrit
            and self.xtr_top == settings.xtr_top
            and self.xtr_bottom == settings.xtr_bottom
            and self.scaling == settings.scaling
        )

    def add(self, point: OperatingPoint) -> None:
        """Inserts a converged point, replacing any existing one at the same α."""
        if not point.converged:
            return
        self.points = [p for p in self.points if abs(p.alpha - point.alpha) > 1e-6]
        self.points.append(point)
        self.points.sort(key=lambda p: p.alpha)

    def column(self, name: str) -> np.ndarray:
        return np.array([getattr(p, name) for p in self.points], dtype=float)

    def __len__(self) -> int:
        return len(self.points)

    def to_text(self) -> str:
        """The polar as a plain-text table with a header block."""
        law = SCALING_LAWS[self.scaling]
        reynolds = f"Reynolds number {law.reynolds_law}"
        lines = [
            "",
            "       rfoil polar",
            "",
            f" Calculated polar for: {self.airfoil}",
            "",
            f" {law.reynolds_type} {law.mach_type} {reynolds:<28}   Mach number {law.mach_law}",
            "",
            f" xtrf =   {self.xtr_top:.3f} (top)        {self.xtr_bottom:.3f} (bottom)",
            f" Mach = {self.mach:7.3f}     Re = {self.reynolds / 1e6:9.3f} e 6     Ncrit = {self.ncrit:7.3f}",
            "",
            "   alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr",
            "  ------ -------- --------- --------- -------- -------- --------",
        ]
        for p in self.points:
            lines.append(
                f"  {p.alpha:6.3f} {p.cl:8.4f} {p.cd:9.5f} {p.cdp:9.5f}"
                f" {p.cm:8.4f} {p.xtr_top:8.4f} {p.xtr_bottom:8.4f}"
            )
        return "\n".join(lines) + "\n"

    def to_csv(self) -> str:
        rows = [",".join(COLUMNS)]
        rows += [",".join(f"{getattr(p, c):.6g}" for c in COLUMNS) for p in self.points]
        return "\n".join(rows) + "\n"

    def save(self, path: str | Path) -> None:
        path = Path(path)
        text = self.to_csv() if path.suffix.lower() == ".csv" else self.to_text()
        path.write_text(text)
