"""``rfoil`` and ``python -m rfoil`` launch the deprecated Qt interface."""

import sys

#: Packages of the optional ``gui`` extra.
GUI_PACKAGES = ("PySide6", "pyqtgraph")


def main() -> int:
    try:
        from .gui.app import main as run_gui
    except ModuleNotFoundError as exc:
        package = (exc.name or "").split(".")[0]
        if package not in GUI_PACKAGES:
            raise
        print(
            f"The Qt interface needs {package}, which is not installed. It is deprecated: use the\n"
            "rfoil-gui application instead (see the README), or install the extra rfoil[gui].",
            file=sys.stderr,
        )
        return 1
    return run_gui()


if __name__ == "__main__":
    sys.exit(main())
