"""Tests of the deprecated Qt interface, run without a display (needs the ``gui`` extra)."""

import os

import pytest
import rfoil

pytest.importorskip("PySide6")

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QApplication
from rfoil.gui.panels.airfoil_panel import AirfoilPanel
from rfoil.gui.polar_tab import PolarTab
from rfoil.gui.session import Session


@pytest.fixture(scope="module")
def app():
    return QApplication.instance() or QApplication([])


@pytest.fixture
def session(app):
    session = Session()
    yield session
    session.shutdown()


def test_flap_replaces_the_previous_one_and_zero_removes_it(session):
    clean = session.airfoil.y
    session.set_flap(0.75, 0.5, 10.0)
    first = session.airfoil.name
    assert first.startswith("NACA 2412 flap 10deg (0.75, ")
    session.set_flap(0.75, 0.5, 5.0)
    assert session.airfoil.name == first.replace("10deg", "5deg")
    session.set_flap(0.75, 0.5, 0.0)
    assert (session.airfoil.name, session.airfoil.y) == ("NACA 2412", clean)


def test_loading_an_airfoil_forgets_the_flap(session):
    session.set_flap(0.75, 0.5, 10.0)
    session.load_naca("0012")
    session.set_flap(0.8, 0.5, -5.0)
    assert session.airfoil.name == "NACA 0012 flap -5deg (0.8, 0)"


def test_airfoil_panel_sets_the_flap_and_reports_errors(session):
    panel = AirfoilPanel(session)
    messages = []
    session.message.connect(messages.append)
    panel.deflection.setValue(8.0)
    panel._set_flap()
    assert session.airfoil.name.startswith("NACA 2412 flap 8deg")
    assert panel.name.text() == session.airfoil.name

    # a hinge ahead of the leading edge of the loaded coordinates
    session.set_airfoil(rfoil.Airfoil("shifted", [x + 2 for x in session.airfoil.x], session.airfoil.y))
    panel._set_flap()
    assert session.airfoil.name == "shifted"
    assert messages[-1].startswith("Error: ")


def test_long_airfoil_names_do_not_widen_the_panel(session):
    panel = AirfoilPanel(session)
    width = panel.minimumSizeHint().width()
    session.set_flap(0.725, 0.45, -12.5)
    assert len(panel.name.text()) > 30
    assert panel.minimumSizeHint().width() == width


@pytest.mark.filterwarnings("error")
def test_imported_polars_are_overlaid_and_can_be_hidden(session, tmp_path):
    tab = PolarTab(session)
    tunnel = tmp_path / "tunnel.csv"
    tunnel.write_text("CL,CD\n0.2,0.0061\n0.6,0.0072\n")  # no angles of attack
    session.load_polar(tunnel)
    session.load_polar(tunnel)
    assert [tab.list.item(i).text() for i in range(tab.list.count())] == ["tunnel  [tunnel.csv]"] * 2
    assert tab.table.item(0, 0).text() == "-"
    assert tab.table.item(0, 1).text() == "0.2000"

    tab.list.item(0).setCheckState(Qt.CheckState.Unchecked)
    session.load_polar(tunnel)
    assert [polar.visible for polar in session.polars] == [False, True, True]
    assert tab.list.item(0).checkState() == Qt.CheckState.Unchecked
    drag_polar = [c for c in tab.plots.plots[0].listDataItems() if c not in tab.plots.markers]
    assert len(drag_polar) == 2
    tab.resize(1200, 700)
    tab.grab()  # the panes without data must still paint
