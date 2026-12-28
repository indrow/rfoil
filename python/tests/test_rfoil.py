"""Tests of the Python API (bindings and polar model)."""

import sys

import pytest
import rfoil
from rfoil.__main__ import main
from rfoil.polar import Polar


@pytest.fixture
def viscous():
    return rfoil.Analysis(rfoil.Airfoil.naca("0012"), settings=rfoil.Settings(reynolds=1e6))


def test_naca_and_parse_round_trip():
    foil = rfoil.Airfoil.naca("2412")
    again = rfoil.Airfoil.parse(foil.to_dat())
    assert again.name == "NACA 2412"
    assert len(again) == len(foil)
    thickness, *_ = again.shape()
    assert thickness == pytest.approx(0.12, abs=2e-3)


def test_flap_deflection_sweep_matches_reference():
    foil = rfoil.Airfoil.naca("0012")
    hinge = foil.hinge_point(0.75)
    assert hinge == pytest.approx((0.75, 0.0), abs=1e-9)
    lift = []
    for deflection in (0, 5, 10):
        analysis = rfoil.Analysis(foil.with_flap(*hinge, deflection), settings=rfoil.Settings(reynolds=1e6))
        lift.append(analysis.solve_alpha(0.0).cl)
    assert lift[0] == pytest.approx(0.0, abs=1e-4)
    assert lift[0] < lift[1] < lift[2]
    assert lift[2] == pytest.approx(0.6568, abs=5e-4)  # XFOIL 6.97
    assert foil.with_flap(*hinge, 10).name == "NACA 0012 flap 10deg (0.75, 0)"


def test_invalid_flap_raises_value_error():
    with pytest.raises(ValueError, match="hinge"):
        rfoil.Airfoil.naca("0012").with_flap(1.5, 0.0, 10)


def test_invalid_input_raises_value_error():
    with pytest.raises(ValueError):
        rfoil.Airfoil.naca("99")
    with pytest.raises(ValueError):
        rfoil.Analysis(rfoil.Airfoil.naca("0012"), settings=rfoil.Settings(mach=1.2))


def test_viscous_point_matches_reference(viscous):
    p = viscous.solve_alpha(4.0)
    assert p.converged
    assert p.cl == pytest.approx(0.4278, abs=5e-4)
    assert p.cd == pytest.approx(0.00728, abs=3e-5)
    _, bottom = viscous.boundary_layer()
    assert bottom.te < len(bottom.x)  # wake follows the trailing edge
    assert len(viscous.wake[0]) > 0


def test_progress_callback_sees_iterations(viscous):
    seen = []
    p = viscous.solve_alpha(2.0, progress=seen.append)
    assert len(seen) == p.iterations
    assert seen[-1].rms < 1e-4


def test_sweep_callback_can_stop(viscous):
    points = viscous.sweep_alpha(0, 10, 1, callback=lambda p: p.alpha < 3)
    assert [p.alpha for p in points] == [0, 1, 2, 3]


def test_callback_exception_propagates(viscous):
    def boom(_):
        raise KeyError("stop")

    with pytest.raises(KeyError):
        viscous.sweep_alpha(0, 4, 1, callback=boom)


def test_settings_round_trip(viscous):
    s = viscous.settings
    s.ncrit = 5.0
    s.scaling = "lift"
    viscous.settings = s
    assert viscous.settings.ncrit == 5.0
    assert viscous.settings.scaling == "lift"
    s.scaling = "nonsense"
    with pytest.raises(ValueError):
        viscous.settings = s


def test_polar_accumulates_and_exports(viscous):
    polar = Polar.for_settings("NACA 0012", viscous.settings)
    for p in viscous.sweep_alpha(4, 0, 2):
        polar.add(p)
    polar.add(viscous.solve_alpha(2.0))  # replaces the existing α = 2 point
    assert [p.alpha for p in polar.points] == [0, 2, 4]
    text = polar.to_text()
    assert "Calculated polar for: NACA 0012" in text
    assert len(polar.to_csv().splitlines()) == 4


def test_polars_of_different_scaling_stay_apart():
    settings = [rfoil.Settings(reynolds=1e6, scaling=name) for name in ("fixed", "lift", "lift_speed")]
    polars = [Polar.for_settings("NACA 0012", s) for s in settings]
    assert [[p.matches("NACA 0012", s) for s in settings] for p in polars] == [
        [True, False, False],
        [False, True, False],
        [False, False, True],
    ]
    assert [p.label for p in polars] == [
        "NACA 0012  Re 1M",
        "NACA 0012  Re 1M  type 2",
        "NACA 0012  Re 1M  type 3",
    ]


@pytest.mark.parametrize(
    ("scaling", "line"),
    [
        ("fixed", " 1 1 Reynolds number fixed          Mach number fixed"),
        ("lift", " 2 2 Reynolds number ~ 1/sqrt(CL)   Mach number ~ 1/sqrt(CL)"),
        ("lift_speed", " 3 1 Reynolds number ~ 1/CL         Mach number fixed"),
    ],
)
def test_text_header_records_the_scaling(scaling, line):
    polar = Polar.for_settings("NACA 0012", rfoil.Settings(reynolds=1e6, scaling=scaling))
    assert line in polar.to_text().splitlines()


def test_exported_polar_can_be_loaded_again(viscous, tmp_path):
    polar = Polar.for_settings("NACA 0012", viscous.settings)
    for point in viscous.sweep_alpha(0, 4, 2):
        polar.add(point)

    polar.save(tmp_path / "saved.txt")
    loaded = Polar.load(tmp_path / "saved.txt")
    assert loaded.label == "NACA 0012  Re 1M  [saved.txt]"
    assert loaded.to_text() == polar.to_text()
    assert not loaded.matches("NACA 0012", viscous.settings)

    polar.save(tmp_path / "saved.csv")
    loaded = Polar.load(tmp_path / "saved.csv")
    assert loaded.label == "saved  [saved.csv]"
    assert loaded.to_csv() == polar.to_csv()


def test_loading_something_else_raises_value_error(tmp_path):
    path = tmp_path / "foil.dat"
    path.write_text(rfoil.Airfoil.naca("0012").to_dat())
    with pytest.raises(ValueError, match="column labels"):
        Polar.load(path)


def test_command_without_qt_points_to_the_other_interface(monkeypatch, capsys):
    monkeypatch.setitem(sys.modules, "rfoil.gui.app", None)
    with pytest.raises(ModuleNotFoundError):  # an unrelated failure is not hidden
        main()

    monkeypatch.delitem(sys.modules, "rfoil.gui.app")
    for name in [n for n in sys.modules if n.split(".")[0] == "PySide6"]:
        monkeypatch.delitem(sys.modules, name)
    monkeypatch.setitem(sys.modules, "PySide6", None)
    assert main() == 1
    message = capsys.readouterr().err
    assert "rfoil-gui" in message and "rfoil[gui]" in message
